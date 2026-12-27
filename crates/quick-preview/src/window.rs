use std::time::{Duration, Instant};

use egui::{Color32, ColorImage, Stroke, TextureHandle, TextureOptions};
use sb_media::SeekablePlayer;

use crate::PreviewOptions;

#[cfg(all(target_os = "macos", feature = "window"))]
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct WindowFrame {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    presentation_options: u64,
}

#[cfg(all(target_os = "macos", feature = "window"))]
unsafe extern "C" {
    fn quick_preview_set_expanded(expand: bool, saved: *mut WindowFrame) -> bool;
}

#[cfg(feature = "window")]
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
        Box::new(move |_| Ok(Box::new(Preview::new(options)))),
    )
}

/// Shared FilmCraft viewer. Embedded hosts supply egui input and handle viewport commands.
pub struct Preview {
    #[cfg(all(target_os = "macos", feature = "window"))]
    standalone_frame: Option<WindowFrame>,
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
    hover: Option<HoverPreview>,
    seek_pending: bool,
    preview_size: (u32, u32),
    opening_started: Option<Instant>,
}

/// A separate, paced FilmCraft lane so hovering never moves the watched video.
struct HoverPreview {
    player: SeekablePlayer,
    texture: Option<TextureHandle>,
    sought: f64,
    sought_at: Instant,
    hot_at: Instant,
    pointer_x: f32,
    landed: bool,
}

impl Preview {
    /// Probes media synchronously. Construct off the UI thread for remote files.
    pub fn new(options: PreviewOptions) -> Self {
        let meta = sb_media::probe(&options.path);
        let duration = meta.as_ref().and_then(|m| m.duration).unwrap_or(0.0);
        let (source_w, source_h, rotation) =
            meta.as_ref()
                .map_or((options.width as f64, options.height as f64, 0.0), |m| {
                    (
                        m.width.unwrap_or(options.width as u64) as f64,
                        m.height.unwrap_or(options.height as u64) as f64,
                        m.rotation.unwrap_or(0.0),
                    )
                });
        let preview_size = thumbnail_size(source_w, source_h, rotation);
        let playing = options.autoplay;
        let player = playing.then(|| Self::spawn(&options, 0.0)).flatten();
        let error = if player.is_none() && playing {
            Some("Could not open video".into())
        } else {
            None
        };
        Self {
            #[cfg(all(target_os = "macos", feature = "window"))]
            standalone_frame: None,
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
            hover: None,
            seek_pending: false,
            preview_size,
            opening_started: None,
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
        self.hover = None;
        self.seek_pending = true;
        if let Some(player) = &self.player {
            player.seek(self.position, false);
        } else {
            // Show the requested frame even while paused. A subsequent pause
            // keeps the last texture on screen.
            self.player = Self::spawn(&self.options, self.position);
        }
    }

    fn expand(&mut self, ctx: &egui::Context) {
        // A user-triggered size change is immediate, even if the initial
        // appearance has not quite finished.
        self.opening_started = Some(Instant::now() - Duration::from_millis(180));
        #[cfg(all(target_os = "macos", feature = "window"))]
        if let Some(frame) = &mut self.standalone_frame {
            if unsafe { quick_preview_set_expanded(!self.expanded, frame) } {
                self.expanded = !self.expanded;
            }
            ctx.request_repaint();
            return;
        }
        self.expanded = !self.expanded;
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(self.expanded));
        ctx.request_repaint();
    }

    fn opening_progress(&self) -> f32 {
        let Some(started) = self.opening_started else {
            return 0.0;
        };
        let p = (started.elapsed().as_secs_f32() / 0.18).min(1.0);
        1.0 - (1.0 - p).powi(3)
    }

    fn step_hover(&mut self, ctx: &egui::Context, target: Option<(f64, f32)>) {
        let now = Instant::now();
        if let Some((time, pointer_x)) =
            target.filter(|_| self.texture.is_some() && !self.seek_pending)
        {
            if self.hover.is_none() {
                let (w, h) = self.preview_size;
                self.hover =
                    Self::spawn_preview(&self.options, w, h, time).map(|player| HoverPreview {
                        player,
                        texture: None,
                        sought: time,
                        sought_at: now,
                        hot_at: now,
                        pointer_x,
                        landed: false,
                    });
            }
            if let Some(hover) = &mut self.hover {
                hover.hot_at = now;
                hover.pointer_x = pointer_x;
                let moved = (time - hover.sought).abs() > 0.002 * self.duration.max(1.0);
                let min_gap = if hover.landed { 60 } else { 120 };
                if moved && hover.sought_at.elapsed() >= Duration::from_millis(min_gap) {
                    hover.player.seek(time, false);
                    hover.sought = time;
                    hover.sought_at = now;
                    hover.landed = false;
                }
                if let Some(rgba) = hover.player.take_frame() {
                    let image = ColorImage::from_rgba_unmultiplied(
                        [hover.player.w as usize, hover.player.h as usize],
                        &rgba,
                    );
                    if let Some(texture) = &mut hover.texture {
                        texture.set(image, TextureOptions::LINEAR);
                    } else {
                        hover.texture =
                            Some(ctx.load_texture("seek-hover", image, TextureOptions::LINEAR));
                    }
                    hover.player.recycle(rgba);
                    hover.landed = true;
                }
                if hover.player.failed() {
                    self.hover = None;
                }
            }
        } else if self
            .hover
            .as_ref()
            .is_some_and(|hover| hover.hot_at.elapsed() >= Duration::from_secs(2))
        {
            self.hover = None;
        }
    }

    fn spawn_preview(options: &PreviewOptions, w: u32, h: u32, at: f64) -> Option<SeekablePlayer> {
        SeekablePlayer::spawn(&options.path, w, h, at, None)
    }
}

#[cfg(feature = "window")]
impl eframe::App for Preview {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // The default eframe clear has alpha 180. In a transparent borderless
        // window that paints a square veil around our rounded content.
        [0.0, 0.0, 0.0, 0.0]
    }

    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        #[cfg(target_os = "macos")]
        self.standalone_frame.get_or_insert_with(Default::default);
        self.draw(root);
    }
}

impl Preview {
    /// Pass the actual expansion state on item changes.
    pub fn set_expanded(&mut self, expanded: bool) {
        self.expanded = expanded;
    }

    /// True once the current video's first frame has reached egui.
    pub fn has_frame(&self) -> bool {
        self.texture.is_some()
    }

    /// Render the shared controls and video into a host-provided root UI.
    pub fn draw(&mut self, root: &mut egui::Ui) {
        let ctx = root.ctx().clone();
        self.opening_started.get_or_insert_with(Instant::now);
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
                self.seek_pending = false;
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
                let opening = self.opening_progress();
                let scale = 0.82 + 0.18 * opening;
                let picture_rect = egui::Rect::from_center_size(
                    rect.center() + egui::vec2(0.0, 20.0 * (1.0 - opening)),
                    rect.size() * scale,
                );
                let previous_opacity = ui.opacity();
                ui.set_opacity(previous_opacity * (0.35 + 0.65 * opening));
                let corner_radius = if self.expanded { 0 } else { 12 };
                ui.painter()
                    .rect_filled(picture_rect, corner_radius, Color32::BLACK);
                let mut image_hit = picture_rect;
                if let Some(texture) = &self.texture {
                    let size = texture.size_vec2();
                    let fit = (picture_rect.width() / size.x).min(picture_rect.height() / size.y);
                    let image_rect =
                        egui::Rect::from_center_size(picture_rect.center(), size * fit);
                    image_hit = image_rect;
                    ui.put(
                        image_rect,
                        egui::Image::new((texture.id(), image_rect.size()))
                            .corner_radius(corner_radius),
                    );
                } else if let Some(error) = &self.error {
                    ui.painter().text(
                        picture_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        error,
                        egui::FontId::proportional(15.0),
                        Color32::WHITE,
                    );
                }
                ui.set_opacity(previous_opacity);

                // The picture is the double-click and drag surface. Reserve
                // the actual transport overlay for its own gestures.
                let transport_rect = egui::Rect::from_min_max(
                    egui::pos2(rect.left() + 14.0, rect.bottom() - 68.0),
                    egui::pos2(rect.right() - 14.0, rect.bottom() - 14.0),
                );
                let response = ui.interact(
                    image_hit,
                    ui.scope_id().with("video"),
                    egui::Sense::click_and_drag(),
                );
                let on_transport = ctx
                    .input(|i| i.pointer.interact_pos())
                    .is_some_and(|p| transport_rect.contains(p));
                if opening >= 1.0 && !on_transport && response.double_clicked() {
                    self.expand(&ctx);
                }
                if opening >= 1.0
                    && !self.expanded
                    && !on_transport
                    && response.drag_started_by(egui::PointerButton::Primary)
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                let now = ctx.input(|i| i.time);
                let dt = (now - self.last_ui_time).max(0.0) as f32;
                self.last_ui_time = now;
                if opening < 1.0 {
                    self.controls_opacity = 0.0;
                } else if ctx.input(|i| i.pointer.hover_pos().is_some_and(|p| rect.contains(p))) {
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
                    let hover_target = ctx
                        .input(|i| i.pointer.hover_pos())
                        .filter(|p| {
                            seek_hit.contains(*p)
                                && self.duration > 0.0
                                && !ctx.input(|i| i.pointer.primary_down())
                        })
                        .map(|p| {
                            let fraction = ((p.x - track.left()) / track.width()).clamp(0.0, 1.0);
                            (fraction as f64 * self.duration, p.x)
                        });
                    self.step_hover(&ctx, hover_target);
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
                    if let Some(hover) = &self.hover
                        && let Some(texture) = &hover.texture
                    {
                        let fade =
                            (1.0 - hover.hot_at.elapsed().as_secs_f32() / 0.15).clamp(0.0, 1.0);
                        if fade > 0.0 {
                            let max_w = (rect.width() - 32.0).clamp(80.0, 240.0);
                            let max_h = (controls.top() - rect.top() - 40.0).clamp(40.0, 160.0);
                            let scale =
                                (max_w / hover.player.w as f32).min(max_h / hover.player.h as f32);
                            let image_size = egui::vec2(
                                hover.player.w as f32 * scale,
                                hover.player.h as f32 * scale,
                            );
                            let box_size = image_size + egui::vec2(12.0, 32.0);
                            let x = (hover.pointer_x - box_size.x * 0.5)
                                .clamp(rect.left() + 8.0, rect.right() - box_size.x - 8.0);
                            let box_rect = egui::Rect::from_min_size(
                                egui::pos2(x, controls.top() - box_size.y - 8.0),
                                box_size,
                            );
                            ui.set_opacity(previous_opacity * self.controls_opacity * fade);
                            ui.painter()
                                .rect_filled(box_rect, 9.0, Color32::from_black_alpha(225));
                            let image_rect = egui::Rect::from_min_size(
                                box_rect.min + egui::vec2(6.0, 6.0),
                                image_size,
                            );
                            ui.put(
                                image_rect,
                                egui::Image::new((texture.id(), image_size)).corner_radius(6),
                            );
                            ui.painter().text(
                                egui::pos2(box_rect.center().x, box_rect.bottom() - 7.0),
                                egui::Align2::CENTER_BOTTOM,
                                clock(hover.player.position()),
                                egui::FontId::proportional(11.0),
                                Color32::WHITE,
                            );
                            ui.set_opacity(previous_opacity * self.controls_opacity);
                        }
                    }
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
                    if (seek.clicked() || seek.dragged())
                        && self.duration > 0.0
                        && let Some(pointer) = seek.interact_pointer_pos()
                    {
                        let fraction = ((pointer.x - track.left()) / track.width()).clamp(0.0, 1.0);
                        self.seek(fraction as f64 * self.duration);
                    }
                    ui.set_opacity(previous_opacity);
                } else {
                    self.step_hover(&ctx, None);
                }
            });
        let opening = self.opening_progress() < 1.0;
        let fading = self.controls_opacity > 0.0 && self.controls_opacity < 1.0;
        let preview_hot = self
            .hover
            .as_ref()
            .is_some_and(|h| h.hot_at.elapsed() < Duration::from_millis(200));
        ctx.request_repaint_after(Duration::from_millis(
            if self.playing || opening || fading || preview_hot {
                16
            } else {
                100
            },
        ));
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

fn thumbnail_size(width: f64, height: f64, rotation: f64) -> (u32, u32) {
    let (mut width, mut height) = (width.max(1.0), height.max(1.0));
    if (rotation.rem_euclid(180.0) - 90.0).abs() < 1.0 {
        std::mem::swap(&mut width, &mut height);
    }
    let scale = (240.0 / width).min(160.0 / height);
    (
        (width * scale).round().max(2.0) as u32,
        (height * scale).round().max(2.0) as u32,
    )
}

#[cfg(test)]
mod tests {
    use super::thumbnail_size;

    #[test]
    fn hover_preview_fits_landscape_portrait_and_rotated_sources() {
        assert_eq!(thumbnail_size(1920.0, 1080.0, 0.0), (240, 135));
        assert_eq!(thumbnail_size(1080.0, 1920.0, 0.0), (90, 160));
        assert_eq!(thumbnail_size(1920.0, 1080.0, 90.0), (90, 160));
    }
}
