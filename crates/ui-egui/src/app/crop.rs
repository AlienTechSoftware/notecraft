//! Crop one image placement. The page points at a derived PNG; the source is never overwritten.
use super::NoteCraftApp;
use egui::{Color32, Key, Pos2, Rect, Stroke, Ui, pos2, vec2};
use notecraft_formats::Block;
use sha2::{Digest, Sha256};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Bounds([i32; 4]);

impl Bounds {
    fn full(w: i32, h: i32) -> Self {
        Self([0, 0, w, h])
    }
    // Handle positions form a three-by-three grid. The middle translates the box.
    fn adjust(&mut self, handle: usize, dx: i32, dy: i32, size: [i32; 2]) {
        for (i, side, delta) in [(0, handle % 3, dx), (1, handle / 3, dy)] {
            let a = self.0[i];
            let b = self.0[i + 2];
            match side {
                0 => self.0[i] = (a + delta).clamp(0, b - 1),
                2 => self.0[i + 2] = (b + delta).clamp(a + 1, size[i]),
                _ if handle == 4 => {
                    let delta = delta.clamp(-a, size[i] - b);
                    self.0[i] += delta;
                    self.0[i + 2] += delta;
                }
                _ => {}
            }
        }
    }
}

type Original = (String, Option<f32>, Option<f32>);
pub(super) struct Crop {
    pub(super) dir: PathBuf,
    block: usize,
    src: String,
    image: image::DynamicImage,
    texture: Option<egui::TextureHandle>,
    bounds: Bounds,
    original: Option<Original>,
    active: usize,
    drag: Option<(Pos2, Bounds)>,
}

fn key(dir: &std::path::Path, bytes: &[u8], link: &str) -> String {
    let mut digest = Sha256::new();
    digest.update(dir.as_os_str().as_encoded_bytes());
    digest.update([0]);
    digest.update(bytes);
    digest.update(link.as_bytes());
    format!("picture_crop_{:x}", digest.finalize())
}

impl NoteCraftApp {
    pub(super) fn start_crop(&mut self, block: usize, src: String) {
        let Some(ed) = self.editor.as_ref().filter(|e| e.writable && !e.locked && !self.page_conflict) else {
            self.complain(crate::tl_id!("ui.page_is_read_only"));
            return;
        };
        if !matches!(ed.blocks.get(block), Some(Block::Image { src: link, .. }) if link == &src) {
            return;
        }
        let Ok((_, _, bytes)) = crate::imagemenu::validate_and_read_image(&ed.dir, &src) else {
            self.complain(crate::tl_id!("ui.crop_read_error"));
            return;
        };
        let Ok(image) = image::load_from_memory(&bytes) else {
            self.complain(crate::tl_id!("ui.crop_format"));
            return;
        };
        let bounds = Bounds::full(image.width() as i32, image.height() as i32);
        let original = self.session.settings.get(&key(&ed.dir, &bytes, &src)).and_then(|s| serde_json::from_str(&s).ok());
        self.crop = Some(Crop { dir: ed.dir.clone(), block, src, image, texture: None, bounds, original, active: 8, drag: None });
    }

    fn apply_crop(&mut self, c: Crop, reset: bool) -> Result<(), String> {
        let Some(ed) = self.editor.as_mut().filter(|e| e.dir == c.dir && e.writable && !e.locked && !self.page_conflict) else {
            return Err(crate::tl_id!("ui.page_is_read_only").into());
        };
        let Some(Block::Image { src, width, height, .. }) = ed.blocks.get(c.block) else { return Err(crate::tl_id!("ui.crop_changed").into()) };
        if src != &c.src {
            return Err(crate::tl_id!("ui.crop_changed").into());
        }
        let (new_src, w, h) = if reset {
            let old = c.original.ok_or(crate::tl_id!("ui.crop_no_original"))?;
            crate::imagemenu::validate_and_read_image(&c.dir, &old.0).map_err(|_| crate::tl_id!("ui.crop_no_original"))?;
            old
        } else {
            let [l, t, r, b] = c.bounds.0;
            let (iw, ih) = (c.image.width(), c.image.height());
            if c.bounds == Bounds::full(iw as i32, ih as i32) {
                return Ok(());
            }
            let (cw, ch) = ((r - l) as u32, (b - t) as u32);
            let cropped = c.image.crop_imm(l as u32, t as u32, cw, ch);
            let mut buf = std::io::Cursor::new(Vec::new());
            cropped.write_to(&mut buf, image::ImageFormat::Png).map_err(|e| e.to_string())?;
            let original = c.original.unwrap_or_else(|| (src.clone(), *width, *height));
            let metadata = serde_json::to_string(&original).map_err(|e| e.to_string())?;
            let link = notecraft_store::assets::attach_bytes(&c.dir, "crop.png", buf.get_ref()).map_err(|e| e.to_string())?;
            if let Err(e) = self.session.settings.set(&key(&c.dir, buf.get_ref(), &link), &metadata) {
                let _ = notecraft_store::assets::remove(&c.dir, link.trim_start_matches("assets/"));
                return Err(e.to_string());
            }
            (link, width.map(|v| (v * cw as f32 / iw as f32).max(1.)), height.map(|v| (v * ch as f32 / ih as f32).max(1.)))
        };
        Self::remember_step(ed);
        if let Block::Image { src, width, height, .. } = &mut ed.blocks[c.block] {
            *src = new_src;
            *width = w;
            *height = h;
        }
        ed.rebuild_body();
        Self::mark_dirty_from_blocks(ed);
        Self::remember_edit(ed);
        ed.attachments = notecraft_store::assets::list(&c.dir);
        self.say(if reset { crate::tl_id!("ui.crop_restored") } else { crate::tl_id!("ui.crop_done") });
        Ok(())
    }

    pub(super) fn crop_view(&mut self, ui: &mut Ui) {
        let Some(mut c) = self.crop.take() else { return };
        match c.draw(ui, &self.tokens) {
            Action::Stay => self.crop = Some(c),
            Action::Cancel => {}
            action => {
                if let Err(e) = self.apply_crop(c, matches!(action, Action::Reset)) {
                    self.complain(&e)
                }
            }
        }
        if self.crop.is_none() {
            ui.ctx().request_repaint();
        }
    }
}

enum Action {
    Stay,
    Apply,
    Reset,
    Cancel,
}

impl Crop {
    fn draw(&mut self, ui: &mut Ui, tokens: &crate::theme::Tokens) -> Action {
        let mut action = Action::Stay;
        let (w, h) = (self.image.width() as i32, self.image.height() as i32);
        let size = [w, h];
        let step = if ui.input(|i| i.modifiers.shift) { 10 } else { 1 };
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            return Action::Cancel;
        }
        if ui.input(|i| i.key_pressed(Key::Enter)) {
            return Action::Apply;
        }
        if ui.input(|i| i.key_pressed(Key::Tab)) {
            self.active = (self.active + if step == 10 { 8 } else { 1 }) % 9;
        }
        for (k, x, y) in [(Key::ArrowUp, 0, -1), (Key::ArrowDown, 0, 1), (Key::ArrowLeft, -1, 0), (Key::ArrowRight, 1, 0)] {
            if ui.input(|i| i.key_pressed(k)) {
                self.bounds.adjust(self.active, x * step, y * step, size)
            }
        }
        let accent = tokens.accent;
        ui.add_space(10.);
        ui.horizontal_wrapped(|ui| {
            ui.add_space(16.);
            ui.heading(crate::tl_id!("ui.crop_title"));
            let [l, t, r, b] = self.bounds.0;
            ui.label(format!("{} × {} px", r - l, b - t));
            ui.separator();
            if ui.button(crate::tl_id!("ui.crop_apply")).clicked() {
                action = Action::Apply
            }
            if ui.button(crate::tl_id!("ui.cancel")).clicked() {
                action = Action::Cancel
            }
            if ui.button(crate::tl_id!("ui.crop_start_over")).clicked() {
                self.bounds = Bounds::full(w, h)
            }
            if ui.add_enabled(self.original.is_some(), egui::Button::new(crate::tl_id!("ui.crop_reset"))).clicked() {
                action = Action::Reset
            }
        });
        ui.add_space(8.);
        ui.horizontal_wrapped(|ui| {
            ui.add_space(16.);
            ui.label(crate::tl_id!("ui.crop_hint"));
        });
        ui.add_space(10.);
        let (canvas, response) = ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
        let avail = canvas.shrink(24.).size();
        let scale = (avail.x / w as f32).min(avail.y / h as f32).clamp(0.0001, 6.0);
        let rect = Rect::from_center_size(canvas.center(), vec2(w as f32, h as f32) * scale);
        let texture = self.texture.get_or_insert_with(|| {
            let max = ui.ctx().input(|i| i.max_texture_side).min(3072) as u32;
            let preview =
                if self.image.width().max(self.image.height()) > max { self.image.thumbnail(max, max).to_rgba8() } else { self.image.to_rgba8() };
            ui.ctx().load_texture(
                "crop-preview",
                egui::ColorImage::from_rgba_unmultiplied([preview.width() as usize, preview.height() as usize], preview.as_raw()),
                egui::TextureOptions::LINEAR,
            )
        });
        let selected =
            |Bounds([l, t, r, b])| Rect::from_min_max(rect.min + vec2(l as f32, t as f32) * scale, rect.min + vec2(r as f32, b as f32) * scale);
        let handle = |s: Rect, i: usize| pos2([s.left(), s.center().x, s.right()][i % 3], [s.top(), s.center().y, s.bottom()][i / 3]);
        let area = selected(self.bounds);
        if let Some(p) = ui.input(|i| i.pointer.interact_pos()) {
            let hit = (0..9)
                .filter(|i| *i != 4)
                .min_by(|a, b| handle(area, *a).distance(p).total_cmp(&handle(area, *b).distance(p)))
                .filter(|&i| handle(area, i).distance(p) <= 13.)
                .or_else(|| area.contains(p).then_some(4));
            if let Some(i) = hit {
                ui.ctx().set_cursor_icon(match i {
                    0 | 8 => egui::CursorIcon::ResizeNwSe,
                    2 | 6 => egui::CursorIcon::ResizeNeSw,
                    1 | 7 => egui::CursorIcon::ResizeVertical,
                    3 | 5 => egui::CursorIcon::ResizeHorizontal,
                    _ => egui::CursorIcon::Move,
                });
                if ui.input(|i| i.pointer.primary_pressed()) {
                    self.active = i;
                    self.drag = Some((p, self.bounds));
                }
            } else if response.clicked() && !rect.contains(p) && self.drag.is_none() {
                action = Action::Apply
            }
            if let Some((start, initial)) = self.drag {
                self.bounds = initial;
                let delta = (p - start) / scale;
                self.bounds.adjust(self.active, delta.x.round() as i32, delta.y.round() as i32, size);
            }
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.drag = None;
        }
        let s = selected(self.bounds);
        let painter = ui.painter();
        painter.rect_filled(canvas, 0., tokens.code_bg);
        painter.image(texture.id(), rect, Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)), Color32::WHITE);
        for mask in [
            Rect::from_min_max(rect.min, pos2(rect.right(), s.top())),
            Rect::from_min_max(pos2(rect.left(), s.bottom()), rect.max),
            Rect::from_min_max(pos2(rect.left(), s.top()), s.left_bottom()),
            Rect::from_min_max(s.right_top(), pos2(rect.right(), s.bottom())),
        ] {
            painter.rect_filled(mask, 0., Color32::from_black_alpha(165));
        }
        for f in [1. / 3., 2. / 3.] {
            let x = s.left() + s.width() * f;
            let y = s.top() + s.height() * f;
            for line in [[pos2(x, s.top()), pos2(x, s.bottom())], [pos2(s.left(), y), pos2(s.right(), y)]] {
                painter.line_segment(line, Stroke::new(1., Color32::from_white_alpha(165)));
            }
        }
        painter.rect_stroke(s, 0., Stroke::new(2., Color32::WHITE), egui::StrokeKind::Inside);
        for i in 0..9 {
            if i == 4 && self.active != 4 {
                continue;
            }
            let r = Rect::from_center_size(handle(s, i), vec2(13., 13.));
            painter.rect_filled(r, 2., if i == self.active { accent } else { Color32::WHITE });
            painter.rect_stroke(r, 2., Stroke::new(1., Color32::BLACK), egui::StrokeKind::Outside);
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ribbon::Act;
    use notecraft_engine::Session;
    use notecraft_store::{Settings, page, testing::TempDir};

    #[test]
    fn crop_pasted_picture_from_context_menu_with_keyboard() {
        use egui_kittest::kittest::Queryable as _;
        let t = TempDir::new("picture-crop-menu");
        let settings = Settings::at(t.path().join("settings.toml"));
        settings.set("privacy_welcome_seen", "true").expect("settings");
        let mut session = Session::new(&t.path().join("notebooks"), settings).expect("session");
        let dir = notecraft_engine::sample::create_sample(&mut session, None).expect("sample").md_page;
        page::save_body(&dir, "Start\n").expect("page");
        let mut app = NoteCraftApp::new(session);
        app.open_path(&dir.to_string_lossy());
        let mut buf = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(120, 90).write_to(&mut buf, image::ImageFormat::Png).expect("png");
        app.paste_picture(&dir, crate::clipboard::Picture { png: buf.into_inner(), width: 120, height: 90 });
        let mut h = egui_kittest::Harness::builder()
            .with_size(vec2(1400., 800.))
            .with_accessibility_check(false)
            .build_ui_state(|ui, app: &mut NoteCraftApp| app.show(ui), app);
        for _ in 0..8 {
            h.step();
        }
        let hit = h.ctx.data(|d| d.get_temp::<Vec<crate::preview::RenderedImage>>(crate::preview::rendered_images_id())).expect("images");
        let pos = hit.last().expect("picture").rect.center();
        h.event(egui::Event::PointerMoved(pos));
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE });
            h.step();
        }
        for _ in 0..4 {
            h.step();
        }
        h.get_by_label("Crop").click();
        for _ in 0..4 {
            h.step();
        }
        assert!(h.state().crop.is_some());
        let (tx, rx) = std::sync::mpsc::channel();
        h.state_mut().control = Some(rx);
        let (request, reply) = crate::control::ControlRequest::new("engine.commands", serde_json::Value::Null);
        tx.send(request).expect("queue");
        h.state_mut().keyboard_paste_requested = true;
        h.state_mut().keyboard_paste_plain = true;
        h.step();
        assert!(reply.try_recv().expect("control reply during crop").is_ok());
        assert!(!h.state().keyboard_paste_requested && !h.state().keyboard_paste_plain);
        h.key_press_modifiers(egui::Modifiers::NONE, Key::ArrowLeft);
        h.step();
        assert_eq!(h.state().crop.as_ref().expect("crop").bounds, Bounds([0, 0, 119, 90]));
        let before = h.state().editor.as_ref().expect("page").blocks.clone();
        h.key_press_modifiers(egui::Modifiers::NONE, Key::Escape);
        h.step();
        assert!(h.state().crop.is_none());
        assert_eq!(h.state().editor.as_ref().expect("page").blocks, before);
        let picture = hit.last().expect("picture");
        h.state_mut().ribbon_act(Act::CropPicture(picture.block, picture.src.clone()));
        h.step();
        h.key_press_modifiers(egui::Modifiers::NONE, Key::ArrowLeft);
        h.step();
        h.key_press_modifiers(egui::Modifiers::NONE, Key::Enter);
        for _ in 0..3 {
            h.step();
        }
        assert!(h.state().crop.is_none());
        let ed = h.state().editor.as_ref().expect("ed");
        let Block::Image { src, .. } = &ed.blocks[hit.last().expect("picture").block] else { panic!("no picture") };
        assert_eq!(image::image_dimensions(dir.join(src)).expect("dimensions"), (119, 90));
        let src = src.clone();
        let section = h.state().section_of_open_page().expect("section");
        h.state_mut().ribbon_act(Act::CropPicture(picture.block, src));
        assert!(h.state().crop.is_some());
        h.state_mut().protect_section(&section, "test-password").expect("protect");
        assert!(h.state().crop.is_none());
    }

    #[test]
    fn crop_reset_is_scoped_to_the_page() {
        let a = key(std::path::Path::new("first"), b"same pixels", "assets/crop.png");
        let b = key(std::path::Path::new("second"), b"same pixels", "assets/crop.png");
        assert_ne!(a, b);
    }

    #[test]
    fn crop_selection_clamps_and_never_collapses() {
        let mut b = Bounds::full(20, 12);
        b.adjust(0, 99, 99, [20, 12]);
        assert_eq!(b, Bounds([19, 11, 20, 12]));
        b.adjust(8, -100, -100, [20, 12]);
        assert_eq!(b, Bounds([19, 11, 20, 12]));
        b.adjust(4, -3, -5, [20, 12]);
        assert_eq!(b, Bounds([16, 6, 17, 7]));
    }

    #[test]
    fn crop_preserves_original_and_other_placements_and_resets_after_reopen() {
        for html in [false, true] {
            let t = TempDir::new("picture-crop");
            let settings = Settings::at(t.path().join("settings.toml"));
            settings.set("privacy_welcome_seen", "true").expect("settings");
            let mut session = Session::new(&t.path().join("notebooks"), settings).expect("session");
            let sample = notecraft_engine::sample::create_sample(&mut session, None).expect("sample");
            let dir = if html { sample.html_page } else { sample.md_page };
            let pixels = image::RgbaImage::from_fn(20, 12, |x, y| image::Rgba([x as u8, y as u8, 100, 170]));
            let mut buf = std::io::Cursor::new(Vec::new());
            pixels.write_to(&mut buf, image::ImageFormat::Png).expect("png");
            let src = notecraft_store::assets::attach_bytes(&dir, "pic.png", buf.get_ref()).expect("attach");
            let body = if html {
                format!("<p><img src=\"{src}\" alt=\"One\"></p><p>Middle</p><p><img src=\"{src}\" alt=\"Two\"></p>")
            } else {
                format!("![One]({src})\n\nMiddle\n\n![Two]({src})\n")
            };
            page::save_body(&dir, &body).expect("fixture");
            let mut app = NoteCraftApp::new(session);
            app.open_path(&dir.to_string_lossy());
            let ed = app.editor.as_mut().expect("ed");
            let i = ed.blocks.iter().position(|b| matches!(b, Block::Image { .. })).expect("image");
            if let Block::Image { width, height, .. } = &mut ed.blocks[i] {
                *width = Some(2.);
                *height = Some(2.);
            }
            let before = ed.blocks.clone();
            app.ribbon_act(Act::CropPicture(i, src.clone()));
            let ctx = egui::Context::default();
            assert!(app.control_method(&ctx, "ui.undo", &serde_json::Value::Null).is_err());
            assert_eq!(app.editor.as_ref().expect("ed").blocks, before);
            let mut crop = app.crop.take().expect("crop mode");
            crop.bounds = Bounds([3, 2, 4, 3]);
            app.apply_crop(crop, false).expect("apply");
            let after = app.editor.as_ref().expect("ed").blocks.clone();
            let Block::Image { src: link, .. } = &after[i] else { panic!("picture") };
            assert_ne!(&src, link);
            assert_eq!(after[i + 1..], before[i + 1..]);
            assert_eq!(std::fs::read(dir.join(&src)).expect("original"), *buf.get_ref());
            let img = image::open(dir.join(link)).expect("crop").into_rgba8();
            assert_eq!(img.dimensions(), (1, 1));
            assert!(matches!(after[i], Block::Image { width: Some(1.), height: Some(1.), .. }));
            assert_eq!(img.get_pixel(0, 0), pixels.get_pixel(3, 2));
            app.undo();
            assert_eq!(app.editor.as_ref().expect("ed").blocks, before);
            app.redo();
            assert_eq!(app.editor.as_ref().expect("ed").blocks, after);
            app.save();
            let mut reopened =
                NoteCraftApp::new(Session::new(&t.path().join("notebooks"), Settings::at(t.path().join("settings.toml"))).expect("session"));
            reopened.open_path(&dir.to_string_lossy());
            assert!(matches!(reopened.editor.as_ref().expect("page").blocks[i], Block::Image { width: Some(1.), height: Some(1.), .. }));
            reopened.ribbon_act(Act::CropPicture(i, link.clone()));
            let crop = reopened.crop.take().expect("reopen");
            reopened.apply_crop(crop, true).expect("reset");
            assert_eq!(reopened.editor.as_ref().expect("ed").blocks, before);
        }
    }
}
