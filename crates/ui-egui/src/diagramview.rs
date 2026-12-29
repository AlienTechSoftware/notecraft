//! Shows a Mermaid diagram in the window.
//!
//! The drawing is made by `notecraft-diagram` as an SVG picture, in the page's colours, and
//! shown through egui's SVG loader. Native builds draw on a thread of their own. A browser's
//! single-threaded WebAssembly build draws smaller, bounded diagrams in the current frame. The
//! result is kept by source and colours, so an unchanged diagram is not drawn again, and a theme
//! change draws it again in the new colours.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};
#[cfg(any(not(target_arch = "wasm32"), test))]
use std::time::Duration;

use egui::{Color32, Ui, vec2};
use notecraft_diagram::{Palette, draw};
// std's own Instant panics on wasm32-unknown-unknown, which has no clock; web_time is the
// same type everywhere else and performance.now()/Date.now() there.
#[cfg(any(not(target_arch = "wasm32"), test))]
use web_time::Instant;

use crate::theme::{Tokens, mix};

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

fn render_slot(source: &str, palette: &Palette) -> Slot {
    match draw(source, palette) {
        Ok(svg) => {
            let (w, h) = notecraft_diagram::size(&svg).unwrap_or((1.0, 1.0));
            Slot::Ready(Arc::from(svg.into_bytes()), w, h)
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
