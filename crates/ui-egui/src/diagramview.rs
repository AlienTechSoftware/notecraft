//! Shows a Mermaid diagram in the window.
//!
//! The drawing is made by `notecraft-diagram` as an SVG picture, in the page's colours, and
//! shown through egui's SVG loader. Native builds draw on a thread of their own. A browser's
//! single-threaded WebAssembly build draws smaller, bounded diagrams in the current frame. The
//! result is kept by source and colours, so an unchanged diagram is not drawn again, and a theme
//! change draws it again in the new colours.
//!
//! Before it is shown, a drawing's writing is turned into outlines with NoteCraft's own faces
//! first in line (see [`faces`]), so a label in Hindi, Hebrew, Arabic or Chinese is shaped by the
//! faces NoteCraft ships rather than by whatever the computer happens to have.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock};
#[cfg(any(not(target_arch = "wasm32"), test))]
use std::time::Duration;

use egui::{Color32, Ui, vec2};
use notecraft_diagram::{Palette, draw};
// std's own Instant panics on wasm32-unknown-unknown, which has no clock; web_time is the
// same type everywhere else and performance.now()/Date.now() there.
#[cfg(any(not(target_arch = "wasm32"), test))]
use web_time::Instant;

use crate::theme::{Tokens, mix};
use usvg::fontdb::{Database, Family, Query, Source};

/// How many drawings are kept once they stop being asked for. Drawings still being asked for,
/// and drawings still being made, are never dropped to make room, so a page with more diagrams
/// than this still settles; the cache only shrinks back towards this size as diagrams fall out
/// of use.
const CACHE_LIMIT: usize = 128;
/// A drawing still not ready after this long is given up on in the window. Its thread carries on
/// until the renderer returns, but the window stops waiting for it.
#[cfg(not(target_arch = "wasm32"))]
const GIVE_UP: Duration = Duration::from_secs(8);

enum Slot {
    #[cfg(not(target_arch = "wasm32"))]
    Drawing(Instant),
    /// The picture's bytes, and its own width and height.
    Ready(Arc<[u8]>, f32, f32),
    Failed(String),
}

/// One kept drawing, and the frame that last asked for it.
struct Entry {
    slot: Slot,
    /// The `cumulative_pass_nr` that last asked for this drawing.
    last_asked: u64,
}

type Cache = Arc<Mutex<HashMap<u64, Entry>>>;

/// Whether a drawing is still being made. The browser build draws in the frame, so never.
fn still_drawing(slot: &Slot) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        matches!(slot, Slot::Drawing(_))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = slot;
        false
    }
}

/// Drops drawings nobody has asked for since before the last frame, oldest first, until there
/// is room for one more under `limit`. A drawing asked for in frame `pass` or the one before
/// is on the page being drawn (this frame may not have reached it yet), and a drawing still
/// being made has a thread on its way back, so neither is dropped; when everything kept is one
/// of those, the cache grows past `limit` instead of thrashing.
fn make_room(slots: &mut HashMap<u64, Entry>, pass: u64, limit: usize) {
    while slots.len() >= limit {
        let oldest = slots
            .iter()
            .filter(|(_, entry)| entry.last_asked + 1 < pass && !still_drawing(&entry.slot))
            .min_by_key(|(_, entry)| entry.last_asked)
            .map(|(key, _)| *key);
        match oldest {
            Some(key) => {
                slots.remove(&key);
            }
            None => return,
        }
    }
}

/// What showing a diagram came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    /// The picture is on the screen.
    Drawn,
    /// It is being drawn; the window is asked to look again shortly.
    Drawing,
    /// It could not be drawn, and why. The source is still the page's.
    Failed(String),
}

fn hex(c: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

/// The page's colours, as a diagram wants them.
pub fn palette(t: &Tokens) -> Palette {
    Palette {
        background: hex(t.editor),
        fill: hex(mix(t.editor, t.accent, 0.14)),
        border: hex(t.accent),
        text: hex(t.text),
        line: hex(mix(t.editor, t.text, 0.6)),
        label_background: hex(t.editor),
        cluster_fill: hex(mix(t.editor, t.accent, 0.06)),
        cluster_border: hex(mix(t.editor, t.accent, 0.4)),
    }
}

fn key_of(source: &str, palette: &Palette) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    source.hash(&mut h);
    palette.hash(&mut h);
    h.finish()
}

fn cache(ctx: &egui::Context) -> Cache {
    let id = egui::Id::new("notecraft-diagram-cache");
    ctx.data_mut(|d| d.get_temp_mut_or_insert_with::<Cache>(id, || Arc::new(Mutex::new(HashMap::new()))).clone())
}

/// The faces a diagram's writing is drawn with: NoteCraft's own, in the window's fallback order,
/// then the computer's. With `computer` false only NoteCraft's are loaded, as the tests do.
///
/// A label is set in the first family its drawing names that the computer has, the face the
/// renderer measured it with, so it still fits its box. A letter that face lacks is taken from
/// the first face here that has it, and that is one of NoteCraft's: before, it was whichever of
/// the computer's faces came first, which could draw Hindi unshaped or Hebrew slanted. Where no
/// family answers at all, as in a browser, the window's own interface face stands in.
fn database(computer: bool) -> Database {
    use notecraft_text::fonts;
    let mut db = Database::new();
    let ours = std::iter::once(fonts::INTERFACE).chain(fonts::ALL.iter().map(|(_, bytes)| *bytes)).chain([fonts::EMOJI, fonts::EMOJI_MONO]);
    for bytes in ours {
        db.load_font_source(Source::Binary(Arc::new(bytes)));
    }
    if computer {
        db.load_system_fonts();
    }
    let answers = |db: &Database, family: Family| db.query(&Query { families: &[family], ..Query::default() }).is_some();
    if !answers(&db, Family::SansSerif) {
        db.set_sans_serif_family(INTERFACE_FAMILY);
    }
    if !answers(&db, Family::Serif) {
        db.set_serif_family(INTERFACE_FAMILY);
    }
    if !answers(&db, Family::Monospace) {
        db.set_monospace_family(INTERFACE_FAMILY);
    }
    db
}

/// The family name of [`notecraft_text::fonts::INTERFACE`].
const INTERFACE_FAMILY: &str = "Ubuntu";

/// [`database`] with the computer's faces, read once.
fn faces() -> Arc<Database> {
    static FACES: OnceLock<Arc<Database>> = OnceLock::new();
    FACES.get_or_init(|| Arc::new(database(true))).clone()
}

/// The drawing `svg` with its writing turned into outlines set in `fonts`, so the SVG loader,
/// which reads only the computer's faces, has no text left to set. A drawing that cannot be read
/// is given back as it was.
fn outlined(svg: String, fonts: Arc<Database>) -> String {
    let options = usvg::Options { fontdb: fonts, ..usvg::Options::default() };
    match usvg::Tree::from_str(&svg, &options) {
        Ok(tree) => tree.to_string(&usvg::WriteOptions { indent: usvg::Indent::None, ..usvg::WriteOptions::default() }),
        Err(_) => svg,
    }
}

fn render_slot(source: &str, palette: &Palette) -> Slot {
    match draw(source, palette) {
        Ok(svg) => {
            let (w, h) = notecraft_diagram::size(&svg).unwrap_or((1.0, 1.0));
            Slot::Ready(Arc::from(outlined(svg, faces()).into_bytes()), w, h)
        }
        Err(why) => Slot::Failed(why),
    }
}

#[cfg(target_arch = "wasm32")]
fn shown(slot: &Slot) -> Shown {
    match slot {
        Slot::Ready(..) => Shown::Drawn,
        Slot::Failed(why) => Shown::Failed(why.clone()),
    }
}

/// What the cache says about a diagram, starting a drawing when it knows nothing.
pub fn state(ctx: &egui::Context, source: &str, palette: &Palette) -> Shown {
    let key = key_of(source, palette);
    let pass = ctx.cumulative_pass_nr();
    let cache = cache(ctx);
    let Ok(mut slots) = cache.lock() else { return Shown::Failed("The drawings cannot be kept".to_string()) };
    if let Some(entry) = slots.get_mut(&key) {
        entry.last_asked = pass;
        return match &entry.slot {
            Slot::Ready(..) => Shown::Drawn,
            Slot::Failed(why) => Shown::Failed(why.clone()),
            #[cfg(not(target_arch = "wasm32"))]
            Slot::Drawing(since) if since.elapsed() > GIVE_UP => Shown::Failed("The diagram took too long to draw".to_string()),
            #[cfg(not(target_arch = "wasm32"))]
            Slot::Drawing(_) => {
                ctx.request_repaint_after(Duration::from_millis(100));
                Shown::Drawing
            }
        };
    }
    make_room(&mut slots, pass, CACHE_LIMIT);
    #[cfg(target_arch = "wasm32")]
    {
        let slot = render_slot(source, palette);
        let result = shown(&slot);
        slots.insert(key, Entry { slot, last_asked: pass });
        return result;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        slots.insert(key, Entry { slot: Slot::Drawing(Instant::now()), last_asked: pass });
        let (source, palette, done, ctx2) = (source.to_owned(), palette.clone(), cache.clone(), ctx.clone());
        let started = std::thread::Builder::new().name("diagram".into()).spawn(move || {
            let slot = render_slot(&source, &palette);
            if let Ok(mut slots) = done.lock() {
                // Keep the frame that last asked for it, so a finished drawing is not dropped
                // as stale before the page asks for it again.
                let last_asked = slots.get(&key).map_or_else(|| ctx2.cumulative_pass_nr(), |entry| entry.last_asked);
                slots.insert(key, Entry { slot, last_asked });
            }
            ctx2.request_repaint();
        });
        if started.is_err() {
            slots.insert(key, Entry { slot: Slot::Failed("The diagram could not be drawn".to_string()), last_asked: pass });
            return Shown::Failed("The diagram could not be drawn".to_string());
        }
        ctx.request_repaint_after(Duration::from_millis(100));
        Shown::Drawing
    }
}

/// How many of `sources` are drawn, being drawn, and could not be, as the cache stands. It starts
/// nothing: it is for looking, from a script or a test.
pub fn counts(ctx: &egui::Context, sources: &[String], t: &Tokens) -> (usize, usize, usize) {
    let palette = palette(t);
    let cache = cache(ctx);
    let Ok(slots) = cache.lock() else { return (0, 0, sources.len()) };
    let (mut drawn, mut drawing, mut failed) = (0, 0, 0);
    for source in sources {
        match slots.get(&key_of(source, &palette)).map(|entry| &entry.slot) {
            Some(Slot::Ready(..)) => drawn += 1,
            Some(Slot::Failed(_)) => failed += 1,
            _ => drawing += 1,
        }
    }
    (drawn, drawing, failed)
}

/// Draws the diagram `source` in `ui`, as wide as its own size or the room allows, and says what
/// came of it. The caller scrolls: a tall drawing is not squeezed to fit.
pub fn show(ui: &mut Ui, source: &str, t: &Tokens) -> Shown {
    show_zoomed(ui, source, t, 1.0)
}

/// The drawing of `source` as SVG, with its words outlined, once it has been drawn. Asking for a
/// drawing that is not there yet starts it, so a Copy shortly after can have it. `None` while it is
/// still being drawn, and when it cannot be drawn.
pub fn drawing(ctx: &egui::Context, source: &str, palette: &Palette) -> Option<Arc<[u8]>> {
    let _ = state(ctx, source, palette);
    let cache = cache(ctx);
    let slots = cache.lock().ok()?;
    match &slots.get(&key_of(source, palette))?.slot {
        Slot::Ready(bytes, ..) => Some(Arc::clone(bytes)),
        _ => None,
    }
}

/// Draws the diagram at page zoom while keeping the available layout and ribbon unchanged.
pub fn show_zoomed(ui: &mut Ui, source: &str, t: &Tokens, zoom: f32) -> Shown {
    let palette = palette(t);
    let shown = state(ui.ctx(), source, &palette);
    match &shown {
        Shown::Drawn => {
            let key = key_of(source, &palette);
            let ready = cache(ui.ctx()).lock().ok().and_then(|c| match c.get(&key).map(|entry| &entry.slot) {
                Some(Slot::Ready(b, w, h)) => Some((b.clone(), *w, *h)),
                _ => None,
            });
            if let Some((bytes, w, h)) = ready {
                let uri = format!("bytes://diagram-{key:016x}.svg");
                // At its own size, so its writing is the size it was set at; made smaller only
                // when it is wider than the room, or when its picture would be bigger than the
                // graphics card can hold (a window that asks for that panics). The size is given
                // outright, so the loader never works one out for itself.
                let (ppp, side) = (ui.ctx().pixels_per_point(), ui.ctx().input(|i| i.max_texture_side) as f32);
                let scale = notecraft_diagram::fit(w * zoom, h * zoom, ui.available_width(), side, ppp);
                ui.add(egui::Image::from_bytes(uri, egui::load::Bytes::Shared(bytes)).fit_to_exact_size(vec2(w * zoom * scale, h * zoom * scale)));
            }
        }
        Shown::Drawing => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(egui::RichText::new(crate::tl_id!("ui.drawing")).color(t.muted));
            });
        }
        Shown::Failed(why) => {
            ui.label(egui::RichText::new(crate::i18n::format_message_id("ui.not_drawn_why", &[("why", why)])).small().color(t.warn));
        }
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diagram_is_drawn_off_the_frame_and_then_kept() {
        let ctx = egui::Context::default();
        let pal = Palette::default();
        let src = "flowchart TD\n  A[Start] --> B[Done]";
        // The first look starts the drawing and does not wait for it.
        #[cfg(not(target_arch = "wasm32"))]
        assert_eq!(state(&ctx, src, &pal), Shown::Drawing);
        #[cfg(target_arch = "wasm32")]
        assert_eq!(state(&ctx, src, &pal), Shown::Drawn);
        let began = Instant::now();
        let end = loop {
            match state(&ctx, src, &pal) {
                Shown::Drawing if began.elapsed() < Duration::from_secs(20) => std::thread::sleep(Duration::from_millis(10)),
                other => break other,
            }
        };
        assert_eq!(end, Shown::Drawn, "a flowchart is drawn");
        assert_eq!(state(&ctx, src, &pal), Shown::Drawn, "and kept");
    }

    #[test]
    fn a_broken_diagram_fails_with_a_reason_and_is_remembered_as_failed() {
        let ctx = egui::Context::default();
        let pal = Palette::default();
        let src = "flowchart TD\n  A[unclosed --> B(\n  C -->\n  graph ??? \n";
        let began = Instant::now();
        let end = loop {
            match state(&ctx, src, &pal) {
                Shown::Drawing if began.elapsed() < Duration::from_secs(20) => std::thread::sleep(Duration::from_millis(10)),
                other => break other,
            }
        };
        assert!(matches!(end, Shown::Failed(ref why) if !why.is_empty()), "{end:?}");
    }

    /// The family of each face `label`'s letters are drawn with, when the flowchart holding it
    /// is set in `fonts`, and whether any letter was missing from every face.
    fn families_of(label: &str, fonts: Arc<Database>) -> (Vec<String>, bool) {
        let svg = draw(&format!("flowchart LR\n  A[\"{label}\"] --> B[OK]"), &Palette::default()).expect("drawn");
        let tree = usvg::Tree::from_str(&svg, &usvg::Options { fontdb: fonts.clone(), ..usvg::Options::default() }).expect("read");
        let (mut families, mut missing) = (Vec::new(), false);
        fn walk(group: &usvg::Group, label: &str, fonts: &Database, families: &mut Vec<String>, missing: &mut bool) {
            for node in group.children() {
                match node {
                    usvg::Node::Group(g) => walk(g, label, fonts, families, missing),
                    usvg::Node::Text(text) if label.contains(text.chunks().iter().map(|c| c.text()).collect::<String>().trim()) => {
                        for glyph in text.layouted().iter().flat_map(|span| &span.positioned_glyphs) {
                            *missing |= glyph.id.0 == 0;
                            let family = fonts.face(glyph.font).map(|face| face.families[0].0.clone()).unwrap_or_default();
                            if !families.contains(&family) {
                                families.push(family);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        walk(tree.root(), label, &fonts, &mut families, &mut missing);
        (families, missing)
    }

    #[test]
    fn writing_in_every_script_is_set_in_notecrafts_own_faces_on_a_computer_with_none() {
        let fonts = Arc::new(database(false));
        for (label, face) in [
            ("नमस्ते दुनिया", "Noto Sans Devanagari"),
            ("שלום עולם", "Noto Sans Hebrew"),
            ("مرحبا بالعالم", "Noto Naskh Arabic"),
            ("你好世界", "Noto Sans CJK SC"),
            ("Hello world", INTERFACE_FAMILY),
        ] {
            let (families, missing) = families_of(label, fonts.clone());
            assert!(!missing, "{label}: a letter had no face");
            assert!(families.iter().any(|f| f == face), "{label} is set in {families:?}, not {face}");
        }
    }

    #[test]
    fn a_letter_the_computers_face_lacks_comes_from_notecrafts_faces_first() {
        // The computer's faces come after NoteCraft's, so a letter the label's own face lacks is
        // found in NoteCraft's before any face of the computer's that happens to have it.
        let fonts = faces();
        let (families, missing) = families_of("नमस्ते", fonts);
        assert!(!missing);
        assert!(!families.is_empty() && families.iter().all(|f| f == "Noto Sans Devanagari"), "{families:?}");
    }

    #[test]
    fn a_drawing_is_handed_on_with_its_writing_as_outlines() {
        let svg = draw("flowchart LR\n  A[\"שלום\"] --> B[नमस्ते]", &Palette::default()).expect("drawn");
        assert!(svg.contains("<text"), "the renderer writes text");
        let out = outlined(svg.clone(), Arc::new(database(false)));
        assert!(!out.contains("<text"), "no text is left for the loader to set");
        assert!(out.contains("<path"));
        assert_eq!(notecraft_diagram::size(&out), notecraft_diagram::size(&svg), "the same size");
        assert_eq!(outlined("not a drawing".to_string(), Arc::new(Database::new())), "not a drawing", "given back as it was");
    }

    /// Where each glyph of `words` starts, left to right, set in NoteCraft's own faces.
    fn glyph_starts(words: &str) -> Vec<f32> {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="60"><text x="0" y="40" font-family="sans-serif" font-size="30">{words}</text></svg>"#
        );
        let tree = usvg::Tree::from_str(&svg, &usvg::Options { fontdb: Arc::new(database(false)), ..usvg::Options::default() }).expect("read");
        let Some(usvg::Node::Text(text)) = tree.root().children().first() else { panic!("no text") };
        text.layouted().iter().flat_map(|span| &span.positioned_glyphs).map(|glyph| glyph.transform().tx).collect()
    }

    #[test]
    fn a_letter_after_a_letter_and_its_vowel_sign_is_not_drawn_on_top_of_them() {
        // रा is one cluster of two glyphs. Its advance was its widest glyph's, so the space after
        // it, and the next रा, were drawn over its ा (vendor/usvg/NOTECRAFT.md).
        let starts = glyph_starts("रा रा");
        assert_eq!(starts.len(), 5, "{starts:?}");
        assert!(starts.windows(2).all(|pair| pair[1] > pair[0] + 1.0), "every glyph starts right of the one before: {starts:?}");
    }

    /// How much of the box `label` fills is ink, drawn black in NoteCraft's own faces.
    fn ink(label: &str) -> f32 {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="300" height="60"><text x="10" y="45" font-family="sans-serif" font-size="40">{label}</text></svg>"#
        );
        let out = outlined(svg, Arc::new(database(false)));
        let picture = egui_extras::image::load_svg_bytes(out.as_bytes(), &usvg::Options::default()).expect("drawn");
        let inked: Vec<usize> = picture.pixels.iter().enumerate().filter(|(_, c)| c.a() > 128).map(|(i, _)| i % picture.size[0]).collect();
        let (left, right) = (inked.iter().min().copied().unwrap_or(0), inked.iter().max().copied().unwrap_or(0));
        inked.len() as f32 / (right.saturating_sub(left) + 1) as f32
    }

    #[test]
    fn hebrew_is_drawn_at_regular_weight_not_its_faces_thin_default() {
        // Noto Sans Hebrew's default instance is Thin. At Regular its strokes are about as heavy
        // as the interface face's; at Thin it has well under half the ink.
        let (hebrew, latin) = (ink("שלום עולם"), ink("Hello world"));
        assert!(hebrew > 0.6 * latin, "Hebrew {hebrew} against Latin {latin}");
    }

    #[test]
    fn making_room_drops_only_drawings_nobody_asks_for_any_more() {
        let ready = |last_asked| Entry { slot: Slot::Ready(Arc::from(Vec::new()), 1.0, 1.0), last_asked };
        let mut slots: HashMap<u64, Entry> = [(1, ready(1)), (2, ready(2)), (3, ready(9)), (4, ready(10))].into_iter().collect();
        // Frame 10, room for four: the two stale drawings go, oldest first, and the ones asked
        // for last frame and this frame stay even though the cache is still at the limit.
        make_room(&mut slots, 10, 4);
        assert_eq!(slots.len(), 3, "one room made");
        assert!(slots.contains_key(&3) && slots.contains_key(&4), "drawings still asked for are kept");
        assert!(!slots.contains_key(&1), "the oldest stale drawing went first");
        make_room(&mut slots, 10, 3);
        assert!(!slots.contains_key(&2), "the next stale drawing goes when more room is needed");
        // Nothing stale left: the cache stays past the limit rather than dropping a live drawing.
        make_room(&mut slots, 10, 2);
        assert_eq!(slots.len(), 2);
        assert!(slots.contains_key(&3) && slots.contains_key(&4));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn making_room_never_drops_a_drawing_still_being_made() {
        let mut slots: HashMap<u64, Entry> = [
            (1, Entry { slot: Slot::Drawing(Instant::now()), last_asked: 1 }),
            (2, Entry { slot: Slot::Ready(Arc::from(Vec::new()), 1.0, 1.0), last_asked: 1 }),
        ]
        .into_iter()
        .collect();
        make_room(&mut slots, 10, 2);
        assert!(slots.contains_key(&1), "the thread on its way back keeps its place");
        assert!(!slots.contains_key(&2), "the stale finished drawing made the room");
    }

    #[test]
    fn a_page_of_diagrams_past_the_cache_limit_settles_instead_of_redrawing() {
        let ctx = egui::Context::default();
        let tokens = crate::theme::Theme::DEFAULT.tokens();
        let pal = palette(&tokens);
        // More diagrams than the cache used to hold before it cleared itself.
        let sources: Vec<String> = (0..CACHE_LIMIT + 6).map(|i| format!("flowchart TD\n  A{i}[Start {i}] --> B[Done]")).collect();
        let mut settled = vec![false; sources.len()];
        let began = Instant::now();
        loop {
            ctx.begin_pass(egui::RawInput::default());
            let mut all_drawn = true;
            for (i, source) in sources.iter().enumerate() {
                match state(&ctx, source, &pal) {
                    Shown::Drawn => settled[i] = true,
                    Shown::Drawing => {
                        assert!(!settled[i], "diagram {i} went back to drawing after it was drawn");
                        all_drawn = false;
                    }
                    Shown::Failed(why) => panic!("diagram {i} failed: {why}"),
                }
            }
            ctx.end_pass().textures_delta.clear();
            if all_drawn {
                break;
            }
            assert!(began.elapsed() < Duration::from_secs(60), "the diagrams settle");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(counts(&ctx, &sources, &tokens), (sources.len(), 0, 0), "every diagram is drawn and kept");
    }

    #[test]
    fn the_palette_follows_the_theme() {
        let (light, dark) =
            (crate::theme::Theme::DEFAULT.tokens(), crate::theme::Theme { mode: crate::theme::Mode::Dark, ..crate::theme::Theme::DEFAULT }.tokens());
        let (a, b) = (palette(&light), palette(&dark));
        assert_ne!(a.background, b.background);
        assert_ne!(a.text, b.text);
        assert!(a.background.starts_with('#') && a.background.len() == 7);
        assert_ne!(key_of("x", &a), key_of("x", &b), "a theme change draws again");
    }
}
