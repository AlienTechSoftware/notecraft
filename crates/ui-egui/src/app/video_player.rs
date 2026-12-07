//! The video player over the page (issue #548): a video file beside the page, or a link straight
//! to a video file on the web, opens here instead of outside NoteCraft. It loads nothing until
//! Play is pressed; see [`crate::videoplay`].

use super::NoteCraftApp;
use crate::videoplay::{self, Video};
use egui::{Context, vec2};
use std::path::PathBuf;

/// Where the video is, to open it outside NoteCraft as before.
pub(super) enum Outside {
    File(PathBuf),
    Web(String),
}

/// The player and what it shows.
pub(super) struct VideoPanel {
    pub(super) name: String,
    pub(super) video: Video,
    outside: Outside,
    texture: Option<egui::TextureHandle>,
    problem: Option<String>,
    /// Where the bar was dragged to, applied when it is let go.
    dragging: Option<f64>,
}

/// Preserve picture aspect without borrowing room from the controls on a short screen.
fn picture_size(width: f32, height: f32, aspect: f32) -> egui::Vec2 {
    let width = width.min(height / aspect);
    vec2(width, width * aspect)
}

impl NoteCraftApp {
    /// Opens the player for a video file beside the page.
    pub(super) fn open_video_file(&mut self, file: PathBuf) {
        let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let video = Video::new(videoplay::file_source(&file));
        self.video = Some(VideoPanel { name, video, outside: Outside::File(file), texture: None, problem: None, dragging: None });
    }

    /// Opens the player for a video file on the web. Nothing is fetched until Play.
    pub(super) fn open_video_address(&mut self, url: String) {
        let name = url.rsplit('/').next().unwrap_or(&url).split(['?', '#']).next().unwrap_or("").to_string();
        self.video =
            Some(VideoPanel { name, video: Video::new(url.clone()), outside: Outside::Web(url), texture: None, problem: None, dragging: None });
    }

    /// The player, while a video is in it.
    pub(super) fn video_panel(&mut self, ctx: &Context) {
        let Some(panel) = self.video.as_mut() else { return };
        let t = self.tokens;
        if let Err(problem) = panel.video.poll_probe() {
            panel.problem = Some(problem);
        }
        if let Some(frame) = panel.video.take_frame() {
            let image = egui::ColorImage::from_rgba_unmultiplied(frame.size, &frame.rgba);
            match panel.texture.as_mut() {
                Some(texture) => texture.set(image, egui::TextureOptions::LINEAR),
                None => panel.texture = Some(ctx.load_texture("video-player", image, egui::TextureOptions::LINEAR)),
            }
        }
        if let Some(problem) = panel.video.take_playback_error() {
            panel.problem = Some(problem);
        }
        if panel.video.playing() || panel.video.probing() {
            ctx.request_repaint_after(std::time::Duration::from_millis(20));
        }
        let (mut close, mut outside, mut toggle) = (false, false, false);
        let mut seek = None;
        let page = ctx.content_rect();
        let width = (page.width() - 48.0).clamp(1.0, 480.0);
        let body_height = (page.height() - 48.0).max(1.0);
        let picture_height = (body_height - 120.0).max(1.0);
        let aspect = panel.texture.as_ref().map_or(9.0 / 16.0, |tex| tex.size()[1] as f32 / tex.size()[0].max(1) as f32);
        let picture = picture_size(width, picture_height, aspect);
        let top = (page.bottom() - picture.y - 144.0).clamp(page.top(), page.top() + 190.0);
        egui::Window::new(crate::tl_id!("ui.video_player"))
            .id(egui::Id::unique("video-player"))
            .collapsible(false)
            .resizable(false)
            .title_bar(false)
            .constrain_to(page)
            .max_height(body_height)
            .vscroll(true)
            .default_pos(egui::pos2(page.right() - width - 40.0, top))
            .frame(super::modal_frame(&t))
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(crate::tl_id!("ui.close")).clicked() {
                            close = true;
                        }
                        ui.add(egui::Label::new(egui::RichText::new(&panel.name).strong().color(t.text)).truncate());
                    });
                });
                let (rect, _) = ui.allocate_exact_size(vec2(width, picture.y), egui::Sense::hover());
                let rect = egui::Rect::from_center_size(rect.center(), picture);
                ui.painter().rect_filled(rect, 4.0, egui::Color32::BLACK);
                match panel.texture.as_ref() {
                    Some(texture) => {
                        ui.painter().image(
                            texture.id(),
                            rect,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                    }
                    None if panel.video.probing() || panel.video.playing() => {
                        let size = (rect.width().min(rect.height()) - 2.0).clamp(1.0, 24.0);
                        ui.put(egui::Rect::from_center_size(rect.center(), vec2(size, size)), egui::Spinner::new().size(size));
                    }
                    None => {
                        let words = match &panel.outside {
                            Outside::Web(url) => {
                                crate::i18n::format_message_id("ui.video_player_web_waits", &[("host", crate::translate::host(url))])
                            }
                            Outside::File(_) => crate::tl_id!("ui.video_player_waits").to_string(),
                        };
                        // A label, not painted words, so a screen reader reads it too.
                        let text = egui::RichText::new(words).size(13.0).color(egui::Color32::from_gray(220));
                        if rect.height() >= 30.0 && rect.width() >= 60.0 {
                            ui.put(
                                rect.shrink2(vec2(12.0, (rect.height() / 2.0 - 24.0).max(0.0))),
                                egui::Label::new(text).wrap().halign(egui::Align::Center),
                            );
                        }
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    let label = if panel.video.probing() {
                        crate::tl_id!("ui.cancel")
                    } else if panel.video.playing() {
                        crate::tl_id!("ui.playback_pause")
                    } else {
                        crate::tl_id!("ui.playback_play")
                    };
                    if ui.button(label).clicked() {
                        toggle = true;
                    }
                    let now = panel.dragging.unwrap_or_else(|| panel.video.position());
                    match panel.video.seconds() {
                        Some(end) if end > 0.0 => {
                            ui.label(format!("{} / {}", videoplay::clock(now), videoplay::clock(end)));
                            let mut at = now;
                            ui.spacing_mut().slider_width = (ui.available_width() - 12.0).max(1.0);
                            let bar = ui.add(egui::Slider::new(&mut at, 0.0..=end).show_value(false));
                            let bar = bar.on_hover_text(crate::tl_id!("ui.video_player_position"));
                            if bar.dragged() || bar.changed() {
                                panel.dragging = Some(at);
                            }
                            if (bar.drag_stopped() || (bar.changed() && !bar.dragged()))
                                && let Some(to) = panel.dragging.take()
                            {
                                seek = Some(to);
                            }
                        }
                        _ => {
                            ui.label(videoplay::clock(now));
                        }
                    }
                });
                if panel.video.loaded() && panel.video.silent {
                    ui.label(egui::RichText::new(crate::tl_id!("ui.video_player_silent")).size(11.5).color(t.muted));
                }
                if let Some(problem) = &panel.problem {
                    ui.colored_label(t.warn, problem);
                }
                if ui.link(crate::tl_id!("ui.video_player_outside")).clicked() {
                    outside = true;
                }
            });
        if toggle {
            if panel.video.playing() || panel.video.probing() {
                panel.video.pause();
            } else {
                panel.problem = panel.video.play().err();
            }
        }
        if let Some(to) = seek {
            panel.problem = panel.video.seek(to).err();
        }
        if outside {
            panel.video.pause();
            match &panel.outside {
                Outside::Web(url) => ctx.open_url(egui::OpenUrl::new_tab(url.clone())),
                Outside::File(file) => {
                    if let Err(e) = super::open_file_for_viewer(file) {
                        panel.problem = Some(e.to_string());
                    }
                }
            }
        }
        if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !ctx.memory(|m| m.focused().is_some()) {
            self.video = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portrait_picture_fits_the_control_budget_without_distortion() {
        let fit = picture_size(480.0, 240.0, 16.0 / 9.0);
        assert!((fit.y - 240.0).abs() < 0.01);
        assert!((fit.x - 135.0).abs() < 0.01);
        assert_eq!(picture_size(480.0, 480.0, 9.0 / 16.0), vec2(480.0, 270.0));
    }
}
