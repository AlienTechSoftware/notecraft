//! Ink on the page: the layer a pen writes on, over the words and between them.
//!
//! A page is a folder, so its ink is a file in that folder: `ink.svg`, beside `index.md` or
//! `index.html`. Nothing in either page format had to change to allow it, and the ink
//! travels, syncs and backs up with the page because it is simply another file in the same
//! place. A page with no `ink.svg` has never been drawn on.
//!
//! The file is ordinary SVG: filled outlines any browser renders, because SVG has no
//! variable-width stroke. It also carries the pen's own readings in our namespace, which is
//! what lets a stroke be rubbed out or redrawn later (`notecraft_ink::svg`).
//!
//! The pen writes anywhere on the page, as OneNote's does, rather than inside a box. The
//! strokes are kept in the page body's own coordinates, measured from its top left corner,
//! so they stay beside the words they were written against as the window is resized.

use crate::theme::Tokens;
use egui::{Sense, Ui, vec2};
use notecraft_ink::{Dab, Drawing, LineType, Rgb, Stroke, Tool, pick, shape, svg};
use std::path::{Path, PathBuf};

/// What the pen is set to do, as the Draw tab has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pen {
    pub pointer: crate::ribbon::Pointer,
    pub tool: Tool,
    pub colour: Rgb,
    /// In points.
    pub width: f32,
    /// How readily this pen answers pressure; 1 leaves the readings as they came.
    pub gain: f32,
    /// Draw > Automatic Shapes is on: a plain line, box, ellipse or triangle drawn by hand
    /// is redrawn clean when the pen is lifted (issue #294).
    pub auto_shapes: bool,
    /// Which eraser the eraser is (issue #545).
    pub eraser: Eraser,
    /// A scratch-out gesture rubs out the ink under it (issue #569).
    pub scratch_out: bool,
    /// Whole, dashed or dotted.
    pub line: LineType,
}

impl Pen {
    /// A new stroke drawn with this pen, before its first reading.
    pub fn stroke(&self) -> Stroke {
        Stroke { line: self.line, ..Stroke::with_gain(self.tool, self.colour, self.width, self.gain) }
    }
}

impl Default for Pen {
    fn default() -> Self {
        Self {
            pointer: crate::ribbon::Pointer::Write,
            tool: Tool::Pen,
            colour: Rgb::BLACK,
            width: 3.0,
            gain: 1.0,
            auto_shapes: false,
            eraser: Eraser::Stroke,
            scratch_out: false,
            line: LineType::Solid,
        }
    }
}

/// Which eraser the Draw tab's eraser is (issue #545): one that takes away every stroke it
/// touches, as OneNote's Stroke Eraser does, or one that rubs out only the ink under it, in
/// three sizes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Eraser {
    #[default]
    Stroke,
    Small,
    Medium,
    Large,
}

impl Eraser {
    /// In the order the eraser's menu lists them, as OneNote's does.
    pub const ALL: [Eraser; 4] = [Eraser::Small, Eraser::Medium, Eraser::Large, Eraser::Stroke];

    /// What the settings keep.
    pub fn id(self) -> &'static str {
        match self {
            Eraser::Stroke => "stroke",
            Eraser::Small => "small",
            Eraser::Medium => "medium",
            Eraser::Large => "large",
        }
    }

    pub fn parse(id: &str) -> Option<Eraser> {
        Eraser::ALL.into_iter().find(|e| e.id() == id.trim())
    }

    /// Its name, as the menu and the status line give it.
    pub fn label(self) -> &'static str {
        match self {
            Eraser::Stroke => crate::tl_id!("ui.eraser_stroke"),
            Eraser::Small => crate::tl_id!("ui.eraser_small"),
            Eraser::Medium => crate::tl_id!("ui.eraser_medium"),
            Eraser::Large => crate::tl_id!("ui.eraser_large"),
        }
    }

    /// How far from the pointer it reaches, in page points. The stroke eraser follows the pen
    /// in hand, as it always has, with a floor so a fine pen still finds a line.
    pub fn radius(self, pen_width: f32) -> f32 {
        match self {
            Eraser::Stroke => pen_width.max(6.0) / 2.0,
            Eraser::Small => 1.5,
            Eraser::Medium => 4.0,
            Eraser::Large => 9.0,
        }
    }
}

/// The file a page's ink lives in, inside the page's own folder.
pub const FILE: &str = "ink.svg";

/// Whether an image block is the page's own ink, which the page names so that its words
/// and what is on it agree, and so another program opening the page sees the handwriting.
/// NoteCraft itself does not draw it as a picture: it draws the layer.
pub fn is_page_ink(src: &str) -> bool {
    src.trim() == FILE
}

/// Whether an image line in the page is one that names ink.
///
/// Said of a line whose file may be gone, so the file itself cannot be asked: a picture
/// beside the page file (not in `assets/`), an SVG, with `Ink` for its words. That is the
/// line NoteCraft writes, and no line a person would write by hand for a picture of
/// their own, which lives in `assets/` and says what it is a picture of.
pub fn is_ink_line(src: &str, alt: &str) -> bool {
    let src = src.trim();
    !src.contains('/')
        && !src.contains('\\')
        && !src.contains("://")
        && src.to_ascii_lowercase().ends_with(".svg")
        && alt.trim().eq_ignore_ascii_case("Ink")
}

/// An earlier version of NoteCraft put a drawing into the page as a picture, pointing at
/// `assets/drawing-1.svg`. Nothing draws those now, so such a page showed a broken picture
/// where its drawing had been. This says whether an image block is one of them.
pub fn is_old_sheet(src: &str) -> bool {
    let src = src.trim().to_ascii_lowercase();
    src.strip_prefix("assets/drawing-")
        .and_then(|name| name.strip_suffix(".svg"))
        .is_some_and(|name| !name.is_empty() && !name.contains(['/', '\\', ':']))
}

/// How large a page's ink sheet is said to be in the file's `viewBox`. The pen may write
/// past it; the number is only what another program uses to frame the picture.
pub const SHEET_W: f32 = 820.0;
pub const SHEET_H: f32 = 1100.0;

/// The ink of one page.
#[derive(Clone, Debug)]
pub struct Pad {
    /// Where the file is, whether or not it has been written yet.
    pub file: PathBuf,
    /// Each stroke as it was last painted, kept for the next frame (see [`Outlines`]).
    outlines: Outlines,
    pub drawing: Drawing,
    /// Changed since it was last written.
    pub dirty: bool,
    /// How many changes were made to the drawing, so a copy of it can be told from a newer one.
    pub(crate) edits: u64,
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    recovery_offered: bool,
    saved_bytes: Option<Vec<u8>>,
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "linux")))]
    first_ink_retry: Option<FirstInkRetry>,
    saved_fingerprint: std::cell::OnceCell<Option<String>>,
    /// How many strokes in the file were a picture only, with no readings to give back.
    pub flat: usize,
    /// The file holds more than `drawing` does: it could not be read, or some of its lines are
    /// a picture only. Before the file is first written over, it is kept beside the ink.
    pub incomplete: bool,
    /// Where that file was kept, once it has been, for the window to say so.
    pub kept_original: Option<PathBuf>,
    /// The stroke being drawn now, if the pen is down.
    drawing_now: Option<Stroke>,
    /// The strokes being held, by their place in the drawing. Never written to the file:
    /// it is what someone has their hand on at this moment, not part of the page.
    held: Vec<usize>,
    /// The loop being drawn now by the lasso.
    loop_now: Vec<(f32, f32)>,
    /// Where a shape's drag began, which is one of the two corners it is drawn between.
    shape_from: Option<(f32, f32)>,
    /// Distance between the drag endpoints in page points, independent of the generated dabs.
    shape_spread: f32,
    /// The lines of a shape being dragged out after its first, which is `drawing_now`: axes and
    /// a solid's edges and dashes. Laid down with it, as one group.
    shape_rest: Vec<Stroke>,
    /// The groups the page's boxes are in, set by the window before drawing, so a shape of
    /// several lines is given a group no box is in.
    pub(crate) box_groups: Vec<u32>,
    /// Where the pointer was when a move or a stretch began, and the box as it was then.
    grabbed: Option<(egui::Pos2, (f32, f32, f32, f32), Grab)>,
    /// How far held ink was moved by hand in the ordinary pointer since the window last asked,
    /// in page points: the boxes picked up with it follow ([`Pad::take_shift`]).
    shift: (f32, f32),
    /// The current boxes' shared translation limit, in page points, set before drawing.
    /// None when no boxes share the ink's movement.
    pub(crate) minimum_box_shift: Option<(f32, f32)>,
    /// The pointer press whose ink translation also moved page boxes.
    pub(crate) box_move_press: Option<u64>,
    /// The strokes as they were after the last finished change, and before each change the ones
    /// undo can go back to, newest last, with when that change was made. Whatever the change (a
    /// stroke drawn, rubbed out, deleted, moved or stretched), undo puts back what was there.
    kept: Vec<Stroke>,
    /// The strokes as they were before the eraser press under way, for [`Pad::drop_stroke`].
    before_rub: Option<Vec<Stroke>>,
    undo_steps: Vec<(Vec<Stroke>, std::time::Instant)>,
    /// The strokes as they were before each undo, newest last, for redo to put back. A new
    /// change starts a new branch and empties it (issue #155).
    redo_steps: Vec<Vec<Stroke>>,
    /// Changed since the last finished change was kept.
    touched: bool,
    /// What Automatic Shapes last made of a stroke, for the window to say (issue #294).
    recognised: Option<&'static str>,
    /// The box round the whole drawing, with a summary of the strokes it was measured from
    /// ([`Pad::bounds`]).
    bounds_kept: std::cell::Cell<Option<(u64, Option<(f32, f32, f32, f32)>)>>,
}

/// A summary of everything the box round a drawing depends on: each stroke's width and where
/// each of its readings is. Two drawings that summarise alike are taken to have the same box.
fn bounds_summary(drawing: &Drawing) -> u64 {
    const K: u64 = 0x517c_c1b7_2722_0a95;
    let mix = |h: u64, v: u64| (h.rotate_left(5) ^ v).wrapping_mul(K);
    let mut h = mix(0, drawing.strokes.len() as u64);
    for stroke in &drawing.strokes {
        h = mix(h, (u64::from(stroke.width.to_bits()) << 32) | stroke.dabs.len() as u64);
        for d in &stroke.dabs {
            h = mix(h, (u64::from(d.x.to_bits()) << 32) | u64::from(d.y.to_bits()));
        }
    }
    h
}

/// How many changes to the ink undo can go back through.
const INK_UNDO_STEPS: usize = 40;

/// What a press on held ink began.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Grab {
    /// Owns the Ctrl-add press without moving or stretching the selection.
    PickOnly,
    /// Moving the whole of it.
    Move,
    /// Stretching it by the corner opposite this one.
    Corner(bool, bool),
}

impl Pad {
    /// The ink of the page in `page_dir`: what is in its `ink.svg`, or an empty layer when
    /// it has none. Every page has a layer; the file appears the first time the page is
    /// drawn on, so a page nobody has drawn on stays as clean as it was.
    pub fn of_page(page_dir: &Path) -> Pad {
        let file = page_dir.join(FILE);
        let saved_bytes = std::fs::read(&file).ok();
        let read = saved_bytes.as_deref().and_then(|bytes| std::str::from_utf8(bytes).ok()).and_then(|text| svg::read(text).ok());
        // A file that is there but could not be read, or that holds lines with no readings,
        // would lose them the first time the ink is written (issue #157).
        let incomplete = match &read {
            Some((_, flat)) => *flat > 0,
            None => file.exists(),
        };
        let (drawing, flat) = read.unwrap_or_else(|| (Drawing::new(SHEET_W, SHEET_H), 0));
        Pad {
            bounds_kept: std::cell::Cell::new(None),
            outlines: Outlines::default(),
            file,
            drawing,
            dirty: false,
            edits: 0,
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
            recovery_offered: false,
            saved_bytes,
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "linux")))]
            first_ink_retry: None,
            saved_fingerprint: std::cell::OnceCell::new(),
            flat,
            incomplete,
            kept_original: None,
            drawing_now: None,
            held: Vec::new(),
            loop_now: Vec::new(),
            shape_from: None,
            shape_spread: 0.0,
            shape_rest: Vec::new(),
            box_groups: Vec::new(),
            grabbed: None,
            shift: (0.0, 0.0),
            minimum_box_shift: None,
            box_move_press: None,
            kept: Vec::new(),
            before_rub: None,
            undo_steps: Vec::new(),
            redo_steps: Vec::new(),
            touched: false,
            recognised: None,
        }
        .with_kept()
    }

    /// Whether the drawing on disk is still the one this view loaded or last saved.
    pub fn matches_disk(&self) -> bool {
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "linux")))]
        if let Some(retry) = &self.first_ink_retry {
            return retry.open_current(&self.file).is_ok();
        }
        match std::fs::read(&self.file) {
            Ok(bytes) => self.saved_bytes.as_ref() == Some(&bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => self.saved_bytes.is_none(),
            Err(_) => false,
        }
    }

    /// The fingerprint of the exact disk snapshot in this pad, computed only for a search hit.
    fn fingerprint(&self) -> Option<&str> {
        use sha2::{Digest, Sha256};
        self.saved_fingerprint.get_or_init(|| self.saved_bytes.as_deref().map(|bytes| format!("{:x}", Sha256::digest(bytes)))).as_deref()
    }

    /// Writes the ink, with its readings, which is what the page keeps.
    pub fn save(&mut self) -> std::io::Result<()> {
        let write = self.prepare_save();
        let written = write.run();
        self.apply_save(written, true)
    }

    /// What writing the ink now would write, taken from the drawing as it is. The writing itself
    /// ([`InkWrite::run`]) needs nothing more from the pad, so it can be done off the window's
    /// thread: on a synced folder a write waits on the mount, and the pen waited with it.
    pub fn prepare_save(&self) -> InkWrite {
        InkWrite {
            file: self.file.clone(),
            expected: self.saved_bytes.clone(),
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "linux")))]
            first_ink_retry: self.first_ink_retry.clone(),
            // A copy of the strokes, not the file: writing the file out takes time that grows with
            // the page, and it is done where the save is made, off the window's thread.
            drawing: self.has_ink_file_data().then(|| self.drawing.clone()),
            keep_first: self.incomplete,
        }
    }

    fn has_ink_file_data(&self) -> bool {
        !self.drawing.is_empty() || !self.drawing.migrated_sheets.is_empty()
    }

    /// Whether the page had an ink file when it was read or last written.
    pub fn on_disk(&self) -> bool {
        self.saved_bytes.is_some()
    }

    /// Keep only the retry information from a failed staged save, leaving live ink untouched.
    pub(super) fn remember_interrupted_first_save(&mut self, _error: &std::io::Error) {
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "linux")))]
        if self.saved_bytes.is_none()
            && let Some(interrupted) = _error.get_ref().and_then(|cause| cause.downcast_ref::<InterruptedFirstInk>())
        {
            self.first_ink_retry = Some(interrupted.retry.clone());
        }
    }

    /// Takes in a write made from [`Pad::prepare_save`]. `still_current`: nothing was drawn
    /// since it was prepared, so the drawing is now all on disk.
    pub fn apply_save(&mut self, written: std::io::Result<Written>, still_current: bool) -> std::io::Result<()> {
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
        if still_current {
            self.recovery_offered = written.as_ref().err().and_then(|error| error.get_ref()).is_some_and(|error| error.is::<InkTooLarge>());
        }
        if let Err(error) = &written {
            self.remember_interrupted_first_save(error);
        }
        let written = written?;
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "linux")))]
        {
            self.first_ink_retry = None;
        }
        self.saved_bytes = written.bytes;
        self.saved_fingerprint.take();
        self.incomplete = false;
        if written.kept.is_some() {
            self.kept_original = written.kept;
        }
        if still_current {
            self.dirty = false;
        }
        Ok(())
    }

    /// Encode before creating a recovery page so unreadable ink cannot leave a partial copy.
    pub fn prepare_copy(&self) -> std::io::Result<InkCopy> {
        let text = self.has_ink_file_data().then(|| svg_text(&self.drawing)).transpose()?;
        Ok(InkCopy { text, keep_first: self.incomplete })
    }

    /// Commit checked encoding from this pad without redrawing the SVG.
    pub(crate) fn save_prepared(&mut self, copy: InkCopy) -> std::io::Result<()> {
        let written = write_ink_with(
            &self.file,
            self.saved_bytes.as_deref(),
            copy.keep_first,
            copy.text,
            None::<fn() -> std::io::Result<()>>,
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "linux")))]
            self.first_ink_retry.as_ref(),
        );
        self.apply_save(written, true)
    }

    /// Save a related page only after the replacement ink is staged and checked. The old
    /// ink stays on disk unless the page write succeeds and the final ink check still passes.
    pub(crate) fn save_prepared_after(&mut self, copy: InkCopy, save_page: impl FnOnce() -> std::io::Result<()>) -> std::io::Result<()> {
        let written = write_ink_with(
            &self.file,
            self.saved_bytes.as_deref(),
            copy.keep_first,
            copy.text,
            Some(save_page),
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "linux")))]
            self.first_ink_retry.as_ref(),
        );
        self.apply_save(written, true)
    }

    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    pub(super) fn needs_recovery_archive(&self) -> bool {
        self.dirty && self.recovery_offered && !self.drawing.is_empty()
    }

    /// Keep the unsaved page's title, source and standalone ink in one private recovery archive.
    /// Never publish the recovery picture as editable page ink or clear the live edits.
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    pub fn export_recovery(&self, folder: &Path, title: &str, body: &str) -> std::io::Result<PathBuf> {
        write_recovery_archive(&self.drawing, folder, title, body, None, || Ok(()))
    }

    /// Writes it again as a plain picture, beside the ink, for sending somewhere else.
    /// Returns where it was written.
    ///
    /// The picture goes into a file of its own, `ink-picture.svg` or the first of
    /// `ink-picture-2.svg`, `ink-picture-3.svg` … that is free. A file already there may be a
    /// picture saved earlier and kept on purpose, or something else of the owner's under that
    /// name, and is never written over (issue #158).
    pub fn save_plain(&self) -> std::io::Result<PathBuf> {
        let folder = self.file.parent().map(Path::to_path_buf).unwrap_or_default();
        std::fs::create_dir_all(&folder)?;
        let text = svg::write(&self.drawing, svg::Flavour::Plain);
        for n in 1usize..=10_000 {
            let name = if n == 1 { "ink-picture.svg".to_string() } else { format!("ink-picture-{n}.svg") };
            let plain = folder.join(name);
            // `create_new` refuses a name that is taken, even one taken a moment ago.
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&plain) {
                Ok(mut file) => {
                    use std::io::Write;
                    file.write_all(text.as_bytes())?;
                    return Ok(plain);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "every ink-picture name in this folder is taken"))
    }

    /// Imports an old sheet once. Its receipt is serialized with the strokes, so if the
    /// page text still refers to the original after a crash, the next open can finish safely.
    pub fn absorb(&mut self, page_dir: &Path, src: &str) -> Option<usize> {
        use sha2::{Digest, Sha256};
        #[cfg(target_arch = "wasm32")]
        use std::fs::metadata as sheet_metadata;
        #[cfg(not(target_arch = "wasm32"))]
        use std::fs::symlink_metadata as sheet_metadata;

        if !is_old_sheet(src) {
            return None;
        }
        let name = src.trim();
        let name_digest = format!("{:x}", Sha256::digest(name.as_bytes()));
        let recorded = |content: Option<&str>| {
            self.drawing.migrated_sheets.iter().any(|(name, data)| name == &name_digest && content.is_none_or(|content| content == data))
        };
        let file = page_dir.join(name.replace('/', std::path::MAIN_SEPARATOR_STR));
        match sheet_metadata(file.parent()?) {
            Ok(meta) if meta.is_dir() => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && recorded(None) => return Some(0),
            _ => return None,
        }
        match sheet_metadata(&file) {
            Ok(meta) if meta.is_file() && meta.len() <= svg::MAX_BYTES as u64 => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && recorded(None) => return Some(0),
            _ => return None,
        }
        let bytes = std::fs::read(file).ok()?;
        let content_digest = format!("{:x}", Sha256::digest(&bytes));
        if recorded(Some(&content_digest)) {
            return Some(0);
        }
        let (old, flat) = svg::read(std::str::from_utf8(&bytes).ok()?).ok()?;
        let count = old.strokes.len();
        if flat != 0 || old.is_empty() || self.drawing.strokes.len() + count > notecraft_ink::MAX_STROKES {
            return None;
        }
        for stroke in old.strokes {
            self.drawing.add(stroke);
        }
        self.drawing.migrated_sheets.push((name_digest, content_digest));
        self.dirty = true;
        self.edits += 1;
        Some(count)
    }

    /// Takes the last change to the ink back, whatever it was, and keeps it for redo. Only a
    /// change made since the page was opened is taken back: ink that was already on the page
    /// is where the page starts, not a change, and undo used to delete it (issue #156).
    pub fn undo(&mut self) -> bool {
        self.let_go();
        self.settle();
        let Some((before, _)) = self.undo_steps.pop() else { return false };
        self.redo_steps.push(std::mem::replace(&mut self.drawing.strokes, before));
        self.kept = self.drawing.strokes.clone();
        self.dirty = true;
        self.edits += 1;
        true
    }

    /// Puts back the change undo last took back, while nothing new has been done since.
    pub fn redo(&mut self) -> bool {
        self.let_go();
        self.settle();
        let Some(after) = self.redo_steps.pop() else { return false };
        let before = std::mem::replace(&mut self.drawing.strokes, after);
        self.undo_steps.push((before, std::time::Instant::now()));
        self.kept = self.drawing.strokes.clone();
        self.dirty = true;
        self.edits += 1;
        true
    }

    /// Whether redo has anything to put back.
    pub fn can_redo(&self) -> bool {
        !self.redo_steps.is_empty()
    }

    #[cfg(test)]
    pub(super) fn fixture_make_ink_over_limit(&mut self) {
        let mut mark = Stroke::new(Tool::Pen, Rgb::BLACK, 2.0);
        mark.dabs.extend([Dab::new(10.0, 10.0, 1.0), Dab::new(20.0, 20.0, 1.0)]);
        self.drawing.strokes = vec![mark; notecraft_ink::MAX_STROKES + 1];
        self.dirty = true;
        self.edits += 1;
    }

    /// One more stroke on a drawing that is over the limit already.
    #[cfg(test)]
    pub(super) fn fixture_add_stroke_over_limit(&mut self) {
        let last = self.drawing.strokes.last().cloned().expect("a drawing over the limit");
        self.drawing.strokes.push(last);
        self.dirty = true;
        self.edits += 1;
    }

    #[cfg(test)]
    pub(super) fn fixture_draw(&mut self, stroke: Stroke) {
        assert!(self.drawing.add(stroke));
        self.dirty = true;
        self.edits += 1;
    }

    pub fn strokes(&self) -> usize {
        self.drawing.strokes.len()
    }

    /// The strokes on the page, as drawn.
    pub fn drawing(&self) -> &Drawing {
        &self.drawing
    }

    /// The readings of the newest stroke, as `[x, y]` in page points, for `ui.inspect`.
    pub fn last_stroke(&self) -> Vec<[f32; 2]> {
        self.drawing.strokes.last().map(|s| s.dabs.iter().map(|d| [d.x, d.y]).collect()).unwrap_or_default()
    }

    pub fn is_empty(&self) -> bool {
        self.drawing.is_empty() && self.drawing_now.is_none()
    }

    /// Whether a stroke, shape drag, lasso loop, or selection drag is under way right now.
    pub fn stroke_in_progress(&self) -> bool {
        self.drawing_now.is_some() || !self.loop_now.is_empty() || self.grabbed.is_some()
    }

    /// How many strokes are being held.
    pub fn holding(&self) -> usize {
        self.held.len()
    }
    /// A gap between strokes still belongs to the page underneath.
    pub(crate) fn context_target(&self, ui: &Ui, visible: egui::Rect, origin: egui::Pos2, zoom: f32) -> Option<egui::Rect> {
        let bounds = held_box(self, origin, zoom)?;
        if ui.input(|i| i.pointer.secondary_clicked()) {
            let at = ui.ctx().pointer_latest_pos()?;
            if !visible.contains(at) || !ui.clip_rect().contains(at) || ui.ctx().layer_id_at(at) != Some(ui.layer_id()) {
                return None;
            }
            let p = (at - origin) / zoom;
            let stroke = pick::at(&self.drawing, p.x, p.y, 4.0 / zoom)?;
            if !self.held.contains(&stroke) {
                return None;
            }
        }
        Some(bounds)
    }

    /// Whether held ink is being moved or stretched by hand right now.
    pub fn grabbing(&self) -> bool {
        self.grabbed.is_some()
    }

    /// Throws away what the press under way has done: a second finger made it a scroll
    /// (`touch.rs`). A line, a shape or a lasso loop being drawn goes, and what the eraser has
    /// rubbed out comes back. Held ink that was moved stays where it got to. True when ink came
    /// back, which the window has to name and save again.
    pub(crate) fn drop_stroke(&mut self) -> bool {
        self.drawing_now = None;
        self.shape_rest.clear();
        self.shape_from = None;
        self.shape_spread = 0.0;
        self.loop_now.clear();
        match self.before_rub.take() {
            Some(before) if before != self.drawing.strokes => {
                self.drawing.strokes = before;
                self.dirty = true;
                self.edits += 1;
                true
            }
            _ => false,
        }
    }

    /// Lets go of whatever is held, which is what happens when the tool changes or the
    /// page does.
    pub fn let_go(&mut self) {
        self.held.clear();
        self.loop_now.clear();
        self.grabbed = None;
    }

    pub(crate) fn with_kept(mut self) -> Pad {
        self.kept = self.drawing.strokes.clone();
        self
    }

    /// Ends a change once the hand is off: what the ink was before it becomes a step undo can go
    /// back to. Called by the window when no button is down, so a drag is one step, not one a frame.
    pub fn settle(&mut self) -> bool {
        if !self.touched || self.drawing_now.is_some() || self.grabbed.is_some() {
            return false;
        }
        self.touched = false;
        if self.drawing.strokes == self.kept {
            return false;
        }
        let before = std::mem::replace(&mut self.kept, self.drawing.strokes.clone());
        self.undo_steps.push((before, std::time::Instant::now()));
        self.redo_steps.clear();
        if self.undo_steps.len() > INK_UNDO_STEPS {
            self.undo_steps.remove(0);
        }
        true
    }

    /// Lays down the stroke just drawn and the rest of its shape's lines, if it was a shape of
    /// several. Those go in a new group no stroke or box is in, so the shape is picked up and
    /// moved as one thing; all of them together are one step for undo.
    fn lay_down(&mut self, first: Stroke) -> bool {
        let rest = std::mem::take(&mut self.shape_rest);
        if rest.is_empty() {
            return keep_drawn(&mut self.drawing, first);
        }
        let group = notecraft_model::group::fresh(&self.box_groups, &self.stroke_groups());
        let mut changed = false;
        for mut stroke in std::iter::once(first).chain(rest) {
            stroke.group = group;
            changed |= keep_drawn(&mut self.drawing, stroke);
        }
        changed
    }

    /// Keeps a stroke the hand drew and then the shape it was read as, as two steps (issue
    /// #294): undo puts back what the hand drew, and redo the shape again.
    fn add_recognised(&mut self, hand: Stroke, shape: Stroke, kind: &'static str) -> bool {
        if !keep_drawn(&mut self.drawing, hand) {
            return false;
        }
        let before = std::mem::replace(&mut self.kept, self.drawing.strokes.clone());
        self.undo_steps.push((before, std::time::Instant::now()));
        self.redo_steps.clear();
        if self.undo_steps.len() > INK_UNDO_STEPS {
            self.undo_steps.remove(0);
        }
        if let Some(last) = self.drawing.strokes.last_mut() {
            *last = shape;
        }
        self.recognised = Some(kind);
        true
    }

    /// What Automatic Shapes made of the last stroke, once.
    pub fn take_recognised(&mut self) -> Option<&'static str> {
        self.recognised.take()
    }

    /// When the change undo would take back was made, if there is one.
    pub fn newest_change(&self) -> Option<std::time::Instant> {
        self.undo_steps.last().map(|(_, when)| *when)
    }

    /// Whether undo has anything to take back: a change made since the page was opened.
    pub fn can_undo(&self) -> bool {
        !self.undo_steps.is_empty()
    }

    /// Picks up every stroke a selection box touches; `rect` is two corners in page points.
    pub fn hold_touching(&mut self, rect: (f32, f32, f32, f32)) {
        self.let_go();
        self.held = pick::touching(&self.drawing, rect);
    }

    /// Moves the held ink by (`dx`, `dy`) page points: the boxes picked up with it were moved.
    pub fn move_held(&mut self, dx: f32, dy: f32) {
        if self.held.is_empty() || (dx == 0.0 && dy == 0.0) {
            return;
        }
        pick::move_by(&mut self.drawing, &self.held, dx, dy);
        self.dirty = true;
        self.edits += 1;
        self.touched = true;
    }

    /// How far the held ink was moved by hand since this was last asked, if at all.
    pub fn take_shift(&mut self) -> Option<(f32, f32)> {
        let shift = std::mem::take(&mut self.shift);
        (shift != (0.0, 0.0)).then_some(shift)
    }

    /// The box round each stroke, in page points, in the drawing's order.
    pub fn stroke_bounds(&self) -> Vec<[f32; 4]> {
        (0..self.drawing.strokes.len()).map(|i| pick::bounds(&self.drawing, &[i]).map_or([0.0; 4], |(x0, y0, x1, y1)| [x0, y0, x1, y1])).collect()
    }

    /// Moves each stroke by its own amount, in page points, in the drawing's order (Collect All,
    /// issue #23). True when any moved.
    pub fn move_each(&mut self, by: &[(f32, f32)]) -> bool {
        let mut moved = false;
        for (i, (dx, dy)) in by.iter().enumerate().take(self.drawing.strokes.len()) {
            if *dx != 0.0 || *dy != 0.0 {
                pick::move_by(&mut self.drawing, &[i], *dx, *dy);
                moved = true;
            }
        }
        self.dirty |= moved;
        self.edits += u64::from(moved);
        self.touched |= moved;
        moved
    }
    /// Insert Space (issue #164): every stroke whose top is at or below `y`, in page points,
    /// moves down by `dy`, or up when `dy` is negative. True when any moved.
    pub fn shift_below(&mut self, y: f32, dy: f32) -> bool {
        if dy == 0.0 || !dy.is_finite() {
            return false;
        }
        let below: Vec<usize> =
            (0..self.drawing.strokes.len()).filter(|i| pick::bounds(&self.drawing, &[*i]).is_some_and(|(_, top, _, _)| top >= y)).collect();
        if below.is_empty() {
            return false;
        }
        pick::move_by(&mut self.drawing, &below, 0.0, dy);
        self.dirty = true;
        self.edits += 1;
        self.touched = true;
        true
    }

    /// The box round all the ink on the page, in page points. The window asks for it every frame, for how far the
    /// page reaches sideways and above, and on a page of thousands of strokes measuring it took
    /// 4 ms; so it is measured again only when the strokes are not the ones it was measured
    /// from. Telling that reads every reading once, which is a tenth of the measuring.
    pub fn bounds(&self) -> Option<[f32; 4]> {
        let summary = bounds_summary(&self.drawing);
        let found = match self.bounds_kept.get() {
            Some((kept, found)) if kept == summary => found,
            _ => {
                let found = self.drawing.bounds();
                self.bounds_kept.set(Some((summary, found)));
                found
            }
        };
        found.map(|(x0, y0, x1, y1)| [x0, y0, x1, y1])
    }

    /// Turns or mirrors the held ink as one group about the middle of the box round it, so it
    /// stays where it was (issue #544). One step for undo. False when no ink is held.
    pub fn turn_held(&mut self, turn: pick::Turn) -> bool {
        let Some((x0, y0, x1, y1)) = pick::bounds(&self.drawing, &self.held) else { return false };
        pick::turn_about(&mut self.drawing, &self.held, (x0 + x1) / 2.0, (y0 + y1) / 2.0, turn);
        self.dirty = true;
        self.edits += 1;
        self.touched = true;
        self.settle();
        true
    }

    /// Picks up every stroke on the page: what Ink to Text reads when nothing was picked up, as
    /// OneNote converts the whole page then (issue #902).
    pub fn hold_all(&mut self) {
        let all: Vec<usize> = (0..self.drawing.strokes.len()).collect();
        self.hold_also(&all);
    }

    /// Redraws clean each held stroke that is plainly a line, rectangle, ellipse or triangle, as
    /// Automatic Shapes does for a stroke as it is drawn (issue #902), and says how many. One
    /// step for undo; the strokes stay held.
    pub fn shape_held(&mut self) -> usize {
        let mut made = 0;
        for &i in &self.held {
            let Some(stroke) = self.drawing.strokes.get_mut(i) else { continue };
            if let Some(shape) = notecraft_ink::recognise::recognise(stroke) {
                let mut clean = notecraft_ink::recognise::redraw(stroke, shape);
                clean.group = stroke.group;
                *stroke = clean;
                made += 1;
            }
        }
        if made > 0 {
            self.dirty = true;
            self.edits += 1;
            self.touched = true;
            self.settle();
        }
        made
    }

    /// The strokes being held, for Ink to Text to read (issue #271).
    pub fn held_strokes(&self) -> Vec<Stroke> {
        self.held.iter().filter_map(|&i| self.drawing.strokes.get(i).cloned()).collect()
    }

    /// The box round the held ink, in page points: left, top, right, bottom.
    pub fn held_bounds(&self) -> Option<[f32; 4]> {
        pick::bounds(&self.drawing, &self.held).map(|(x0, y0, x1, y1)| [x0, y0, x1, y1])
    }

    /// Removes only the held strokes used by Ink to Text, never the highlighter.
    pub(crate) fn delete_held_writing(&mut self) -> bool {
        self.held.retain(|&i| self.drawing.strokes.get(i).is_some_and(crate::ink_text::is_writing));
        self.delete_held()
    }

    /// Gives the held ink a pen's kind, colour, thickness (issue #664) and line type, and says
    /// whether any changed. It stays held, and the change is one step for undo.
    pub fn restyle_held(&mut self, tool: Tool, colour: Rgb, width: f32, line: LineType) -> bool {
        let mut changed = false;
        let width = Stroke::new(tool, colour, width).width;
        for &i in &self.held {
            if let Some(stroke) = self.drawing.strokes.get_mut(i)
                && (stroke.tool != tool || stroke.colour != colour || (stroke.width - width).abs() > f32::EPSILON || stroke.line != line)
            {
                (stroke.tool, stroke.colour, stroke.width, stroke.line) = (tool, colour, width, line);
                changed = true;
            }
        }
        self.dirty |= changed;
        self.edits += u64::from(changed);
        self.touched |= changed;
        if changed {
            self.settle();
        }
        changed
    }

    /// Gives the held ink one colour, or one thickness in points, keeping each stroke's own kind
    /// of pen (issue #968): what the Pen Properties beside held ink does. Says whether any stroke
    /// changed; the ink stays held, and the change is one step for undo.
    pub fn restyle_held_keeping_pens(&mut self, colour: Option<Rgb>, width: Option<f32>) -> bool {
        let mut changed = false;
        for &i in &self.held {
            if let Some(stroke) = self.drawing.strokes.get_mut(i) {
                let colour = colour.unwrap_or(stroke.colour);
                // The pen's own limits on thickness, as a new stroke of that pen would have.
                let width = width.map_or(stroke.width, |w| Stroke::new(stroke.tool, colour, w).width);
                if stroke.colour != colour || (stroke.width - width).abs() > f32::EPSILON {
                    (stroke.colour, stroke.width) = (colour, width);
                    changed = true;
                }
            }
        }
        self.dirty |= changed;
        self.edits += u64::from(changed);
        self.touched |= changed;
        if changed {
            self.settle();
        }
        changed
    }

    /// The strokes being held, by their place in the drawing, in order.
    pub fn held_places(&self) -> Vec<usize> {
        let mut out = self.held.clone();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Each stroke's group (#738), in the drawing's order; 0 is none.
    pub fn stroke_groups(&self) -> Vec<u32> {
        self.drawing.strokes.iter().map(|s| s.group).collect()
    }

    /// Picks these strokes up as well as what is already held: the rest of a group picked up
    /// by one of its members (#738). Places past the end of the drawing are ignored.
    pub fn hold_also(&mut self, places: &[usize]) {
        self.held.extend(places.iter().copied().filter(|&i| i < self.drawing.strokes.len()));
        self.held.sort_unstable();
        self.held.dedup();
    }

    /// Puts the held ink in group `group`, or in none with 0 (#738), and says whether any
    /// changed. It stays held, and the change is one step for undo.
    pub fn group_held(&mut self, group: u32) -> bool {
        let mut changed = false;
        for &i in &self.held {
            if let Some(stroke) = self.drawing.strokes.get_mut(i)
                && stroke.group != group
            {
                stroke.group = group;
                changed = true;
            }
        }
        self.dirty |= changed;
        self.edits += u64::from(changed);
        self.touched |= changed;
        if changed {
            self.settle();
        }
        changed
    }

    /// Saves the new groups without changing the live drawing or its undo history if the
    /// write fails. Record the ink edit afterwards so it stays paired with the box edit.
    pub(crate) fn save_held_group(&mut self, group: u32) -> std::io::Result<()> {
        if !self.held.iter().any(|&i| self.drawing.strokes.get(i).is_some_and(|stroke| stroke.group != group)) {
            return Ok(());
        }
        let mut write = self.prepare_save();
        if let Some(drawing) = &mut write.drawing {
            for &i in &self.held {
                if let Some(stroke) = drawing.strokes.get_mut(i) {
                    stroke.group = group;
                }
            }
        }
        let written = match write.run() {
            Ok(written) => written,
            Err(error) => return self.apply_save(Err(error), true),
        };
        self.group_held(group);
        self.apply_save(Ok(written), true)
    }

    /// Throws away the held ink and says whether any went.
    pub fn delete_held(&mut self) -> bool {
        let went = pick::remove(&mut self.drawing, &self.held) > 0;
        self.let_go();
        self.dirty |= went;
        self.edits += u64::from(went);
        self.touched |= went;
        went
    }
}

/// The lines of a page's handwriting a search found (issue #549): the ink file they were read
/// from and their boxes in page points, outlined while that page is shown. `scroll` is true until
/// the page has been scrolled to them once.
#[derive(Clone, Debug, PartialEq)]
pub struct FoundInInk {
    pub file: PathBuf,
    pub fingerprint: String,
    pub boxes: Vec<[[f32; 2]; 4]>,
    pub scroll: bool,
}

fn found_in_ink_id() -> egui::Id {
    egui::Id::new("notecraft-found-in-ink")
}

/// Sets, or with `None` clears, the handwriting a search found.
pub fn set_found_in_ink(ctx: &egui::Context, found: Option<FoundInInk>) {
    ctx.data_mut(|d| d.insert_temp(found_in_ink_id(), found));
}

/// The handwriting a search found, while it is outlined.
pub fn found_in_ink(ctx: &egui::Context) -> Option<FoundInInk> {
    ctx.data(|d| d.get_temp::<Option<FoundInInk>>(found_in_ink_id())).flatten()
}

/// Outlines the handwriting a search found when it is this page's ink, and the first time brings
/// it into view.
fn outline_found(ui: &mut Ui, painter: &egui::Painter, origin: egui::Pos2, pad: &Pad, zoom: f32) {
    let Some(mut found) = found_in_ink(ui.ctx()).filter(|found| found.file == pad.file) else { return };
    // Dirty pads no longer describe the reading. The fingerprint also catches already-saved
    // edits, undo/redo and a pinned result opened after the drawing changed.
    if pad.dirty || pad.grabbed.is_some() || pad.fingerprint() != Some(found.fingerprint.as_str()) {
        set_found_in_ink(ui.ctx(), None);
        return;
    }
    let stroke = egui::Stroke::new(2.0, ui.visuals().selection.stroke.color);
    let mut all: Option<egui::Rect> = None;
    for quad in &found.boxes {
        let corners: Vec<egui::Pos2> = quad.iter().map(|p| origin + vec2(p[0] * zoom, p[1] * zoom)).collect();
        let rect = egui::Rect::from_points(&corners).expand(4.0);
        painter.rect_stroke(rect, 3.0, stroke, egui::StrokeKind::Outside);
        all = Some(all.map_or(rect, |all| all.union(rect)));
    }
    if found.scroll
        && let Some(all) = all
    {
        ui.scroll_to_rect(all, Some(egui::Align::Center));
        found.scroll = false;
        set_found_in_ink(ui.ctx(), Some(found));
    }
}

/// Where held ink can be taken hold of on screen this frame, for the boxes under it: a press
/// there is on the ink, not away from what is selected.
pub fn held_area(ctx: &egui::Context) -> Option<egui::Rect> {
    ctx.data(|d| d.get_temp::<egui::Rect>(held_area_id()))
}

/// Where the window asks the ink layer to take the press that is down now as its own: for the
/// one frame after a pen touching the page picked up a pen (issue #9).
pub fn claim_press_id() -> egui::Id {
    egui::Id::new("notecraft-ink-claim-press")
}

/// Asks the ink layer, the next time it is drawn, to take the press that is down as its own.
pub fn claim_press(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(claim_press_id(), true));
}

fn held_area_id() -> egui::Id {
    egui::Id::new("inkpad-held-area")
}

/// The box round the held ink on screen, with the page where it is this frame.
fn held_box(pad: &Pad, origin: egui::Pos2, zoom: f32) -> Option<egui::Rect> {
    let (x0, y0, x1, y1) = pick::bounds(&pad.drawing, &pad.held)?;
    Some(egui::Rect::from_min_max(origin + vec2(x0 * zoom, y0 * zoom), origin + vec2(x1 * zoom, y1 * zoom)).expand(3.0))
}

/// Whether Ctrl (Command on a Mac) is down for a press this frame. The press says so itself, as
/// the boxes' Ctrl and a click reads it, as well as the keys held.
fn ctrl_press(ui: &Ui) -> bool {
    ui.input(|i| {
        i.modifiers.command
            || i.modifiers.ctrl
            || i.events.iter().any(|e| {
                matches!(e, egui::Event::PointerButton { button: egui::PointerButton::Primary, pressed: true, modifiers, .. } if modifiers.command || modifiers.ctrl)
            })
    })
}

/// Whether a press at `p` is on the page, rather than on a menu or palette over it.
fn on_page_layer(ctx: &egui::Context, p: egui::Pos2) -> bool {
    ctx.layer_id_at(p).is_none_or(|layer| layer.order < egui::Order::Foreground)
}

/// What was done from the bar beside held ink.
#[derive(Clone, Copy, Debug, PartialEq)]
enum HeldAct {
    Delete,
    /// Pen Properties: a colour for all of it (issue #968).
    Colour(Rgb),
    /// Pen Properties: a thickness for all of it, in tenths of a point (issue #968).
    Thickness(u16),
}

/// The bar shown beside held ink: Delete (issue #715), so a finger, a pen or a mouse can throw
/// the selection away without a keyboard, and Pen Properties (issue #968), OneNote's menu of a
/// thickness and a colour for the ink picked up. It sits just under the held box, or above it
/// when the box reaches the bottom of the view, on a layer over the page so a press on it
/// reaches it and not the words, the ink or the lasso underneath. Gives what was done and the
/// room the bar and its open menu take.
fn held_bar(ui: &Ui, held_box: egui::Rect, body: egui::Rect, held: (Rgb, f32), t: &Tokens) -> (Option<HeldAct>, egui::Rect) {
    if crate::pagemenu::is_open(ui.ctx()) {
        return (None, egui::Rect::NOTHING);
    }
    const GAP: f32 = 6.0;
    const HEIGHT: f32 = 30.0;
    let view = body.intersect(ui.clip_rect());
    let below = held_box.max.y + GAP + HEIGHT <= view.max.y;
    let (pivot, y) = if below { (egui::Align2::LEFT_TOP, held_box.max.y + GAP) } else { (egui::Align2::LEFT_BOTTOM, held_box.min.y - GAP) };
    let x = held_box.min.x.clamp(view.min.x, (view.max.x - 240.0).max(view.min.x));
    let open_id = egui::Id::new("ink-held-properties-open");
    let mut open = ui.data(|d| d.get_temp::<bool>(open_id)).unwrap_or(false);
    let mut act = None;
    let shown = egui::Area::new(egui::Id::new("ink-held-delete")).order(egui::Order::Foreground).pivot(pivot).fixed_pos(egui::pos2(x, y)).show(
        ui.ctx(),
        |ui| {
            egui::Frame::NONE
                .fill(t.panel)
                .stroke(egui::Stroke::new(1.0, t.container_border))
                .corner_radius(6.0)
                .inner_margin(egui::Margin::same(2))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if ui
                            .add(egui::Button::new(crate::tl_id!("ui.delete_ink")).min_size(vec2(0.0, HEIGHT - 4.0)))
                            .on_hover_text(crate::tl_id!("ui.delete_ink_tip"))
                            .clicked()
                        {
                            act = Some(HeldAct::Delete);
                        }
                        let resp = ui
                            .add(egui::Button::new(crate::tl_id!("ui.pen_properties")).selected(open).min_size(vec2(0.0, HEIGHT - 4.0)))
                            .on_hover_text(crate::tl_id!("ui.pen_properties_tip"));
                        if resp.clicked() {
                            open = !open;
                        }
                    })
                })
        },
    );
    let mut room = shown.response.rect;
    if open {
        let (colour_now, width_now) = held;
        let at = if below { shown.response.rect.left_bottom() + vec2(0.0, 2.0) } else { shown.response.rect.left_top() - vec2(0.0, 2.0) };
        let pivot = if below { egui::Align2::LEFT_TOP } else { egui::Align2::LEFT_BOTTOM };
        crate::floating::note_list_open(ui.ctx());
        let menu =
            egui::Area::new(egui::Id::new("ink-held-properties")).order(egui::Order::Foreground).pivot(pivot).fixed_pos(at).constrain(true).show(
                ui.ctx(),
                |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.label(egui::RichText::new(crate::tl_id!("ui.thickness")).size(11.5).color(t.muted));
                        ui.horizontal(|ui| {
                            for tenths in notecraft_ink::rack::THICKNESSES {
                                let here = (f32::from(tenths) / 10.0 - width_now).abs() < 0.05;
                                let (dot, resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
                                let painter = ui.painter_at(dot);
                                if here {
                                    painter.circle_stroke(dot.center(), 10.0, egui::Stroke::new(1.3, t.accent));
                                } else if resp.hovered() {
                                    painter.circle_filled(dot.center(), 10.0, t.row_hover);
                                }
                                painter.circle_filled(dot.center(), (f32::from(tenths) / 10.0 / 2.0).clamp(1.0, 7.0), t.text);
                                let name = crate::i18n::format_message_id("ui.size_pt", &[("size", &format!("{:.1}", f32::from(tenths) / 10.0))]);
                                let tip = name.clone();
                                resp.widget_info(move || egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, here, name.clone()));
                                if resp.on_hover_text(tip).clicked() {
                                    act = Some(HeldAct::Thickness(tenths));
                                }
                            }
                        });
                        ui.add_space(2.0);
                        for row in notecraft_ink::rack::PALETTE {
                            ui.horizontal(|ui| {
                                for colour in row {
                                    let here = colour == colour_now;
                                    let (cell, resp) = ui.allocate_exact_size(vec2(26.0, 20.0), Sense::click());
                                    let painter = ui.painter_at(cell);
                                    painter.rect_filled(cell.shrink(2.0), 3.0, egui::Color32::from_rgb(colour.0, colour.1, colour.2));
                                    let edge = if here { t.accent } else { crate::theme::mix(t.panel, t.text, 0.25) };
                                    painter.rect_stroke(
                                        cell.shrink(2.0),
                                        3.0,
                                        egui::Stroke::new(if here { 2.0 } else { 0.8 }, edge),
                                        egui::StrokeKind::Outside,
                                    );
                                    let name = crate::i18n::format_message_id(
                                        "ui.colour_hex",
                                        &[("colour", crate::tl!(crate::ribbon::swatch_name(colour))), ("hex", &colour.hex())],
                                    );
                                    let tip = name.clone();
                                    resp.widget_info(move || egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, here, name.clone()));
                                    if resp.on_hover_text(tip).clicked() {
                                        act = Some(HeldAct::Colour(colour));
                                    }
                                }
                            });
                        }
                    })
                },
            );
        room = room.union(menu.response.rect);
    }
    if act == Some(HeldAct::Delete) {
        open = false;
    }
    ui.data_mut(|d| d.insert_temp(open_id, open));
    (act, room)
}

/// Held ink in the ordinary pointer (a selection box picked it up): a drag inside its box moves
/// it, one on a corner stretches it, Delete throws it away and Escape lets go. Only the box
/// takes the pointer, so the words and boxes around it are as they always are.
fn held_in_write(ui: &mut Ui, body: egui::Rect, origin: egui::Pos2, pad: &mut Pad, zoom: f32, modal_owns_keys: bool, t: &Tokens) -> bool {
    let (Some(b), Some(held_box)) = (pick::bounds(&pad.drawing, &pad.held), held_box(pad, origin, zoom)) else {
        pad.let_go();
        ui.data_mut(|d| d.remove::<egui::Rect>(held_area_id()));
        return false;
    };
    let area = held_box.expand(HANDLE / 2.0).intersect(body);
    // The Delete beside the box counts as part of it: a press there must not let go of the ink
    // before the click lands (issue #715). Not while the ink is being moved or stretched.
    if pad.grabbed.is_none() {
        // What the held ink is drawn in now, for the menu to mark: the first stroke's.
        let first = pad.held.first().and_then(|i| pad.drawing.strokes.get(*i)).map_or((Rgb(0, 0, 0), 0.0), |s| (s.colour, s.width));
        let (act, bar) = held_bar(ui, held_box, body, first, t);
        ui.data_mut(|d| d.insert_temp(held_area_id(), area.union(bar)));
        match act {
            Some(HeldAct::Delete) => return pad.delete_held(),
            Some(HeldAct::Colour(colour)) => return pad.restyle_held_keeping_pens(Some(colour), None),
            Some(HeldAct::Thickness(tenths)) => return pad.restyle_held_keeping_pens(None, Some(f32::from(tenths) / 10.0)),
            None => {}
        }
    } else {
        ui.data_mut(|d| d.insert_temp(held_area_id(), area));
    }
    let resp = ui.interact(area, ui.id().with("ink-held"), Sense::drag());
    let here = ui.ctx().pointer_interact_pos().unwrap_or(egui::Pos2::ZERO);
    if resp.hovered() || resp.dragged() {
        let corner = pad.grabbed.map(|(.., g)| g).or_else(|| grab_corner(held_box, here));
        ui.ctx().set_cursor_icon(match corner {
            Some(Grab::Corner(right, bottom)) if right == bottom => egui::CursorIcon::ResizeNwSe,
            Some(Grab::Corner(..)) => egui::CursorIcon::ResizeNeSw,
            _ => egui::CursorIcon::Move,
        });
    }
    // Ctrl and a press on a stroke inside the held box takes it out of what is held, or puts it
    // in, and takes hold of nothing. It is the press that does it, not a click: the box senses
    // only drags, so that a press on it moves the ink at once, and egui counts no clicks on it.
    // A press Draw > Select has already taken hold with (`pick_stroke`) is left alone.
    let ctrl = ctrl_press(ui);
    let pressed = ui.input(|i| i.pointer.primary_pressed().then(|| i.pointer.press_origin()).flatten());
    if ctrl
        && pad.grabbed.is_none()
        && let Some(p) = pressed.filter(|p| area.contains(*p) && on_page_layer(ui.ctx(), *p))
        && let Some(i) = pick::at(&pad.drawing, (p.x - origin.x) / zoom, (p.y - origin.y) / zoom, 3.0)
    {
        match pad.held.iter().position(|h| *h == i) {
            Some(k) => {
                pad.held.remove(k);
            }
            None => pad.held.push(i),
        }
        return false;
    }
    // Keep a grab already taken by Draw > Select's press on a stroke. A plain press moves
    // the ink, even on an endpoint; a Ctrl-add press only keeps ownership of the pointer.
    if resp.drag_started() && pad.grabbed.is_none() && !ctrl {
        let from = ui.input(|i| i.pointer.press_origin()).unwrap_or(here);
        pad.grabbed = Some((from, b, grab_corner(held_box, from).unwrap_or(Grab::Move)));
    }
    let mut changed = false;
    if let Some((from, was, grab)) = pad.grabbed {
        let (dx, dy) = ((here.x - from.x) / zoom, (here.y - from.y) / zoom);
        let (x0, y0, x1, y1) = was;
        if resp.dragged() {
            let now = pick::bounds(&pad.drawing, &pad.held).unwrap_or(was);
            match grab {
                Grab::PickOnly => {}
                Grab::Move => {
                    // Boxes moving with the ink cannot cross the page origin. Stop the
                    // whole selection at the first such edge rather than separating it.
                    let (min_dx, min_dy) = pad.minimum_box_shift.unwrap_or((f32::NEG_INFINITY, f32::NEG_INFINITY));
                    let step = ((x0 + dx - now.0).max(min_dx), (y0 + dy - now.1).max(min_dy));
                    pick::move_by(&mut pad.drawing, &pad.held, step.0, step.1);
                    pad.shift = (pad.shift.0 + step.0, pad.shift.1 + step.1);
                }
                Grab::Corner(right, bottom) => {
                    let (ox, oy) = (if right { x0 } else { x1 }, if bottom { y0 } else { y1 });
                    let (w, h) = ((x1 - x0).max(1.0), (y1 - y0).max(1.0));
                    let want_w = if right { w + dx } else { w - dx };
                    let want_h = if bottom { h + dy } else { h - dy };
                    let have_w = (now.2 - now.0).max(0.001);
                    let have_h = (now.3 - now.1).max(0.001);
                    pick::scale_about(&mut pad.drawing, &pad.held, ox, oy, want_w.max(4.0) / have_w, want_h.max(4.0) / have_h);
                }
            }
            ui.ctx().request_repaint();
        }
        // Let go when the button comes up. Not when this widget is not dragged: in the frame a
        // press on a stroke takes hold, egui has not yet counted it as dragged.
        if !resp.dragged() && !ui.input(|i| i.pointer.primary_down()) {
            changed |= finish_held_drag(pad);
        }
    }
    if !modal_owns_keys {
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            changed |= finish_held_drag(pad);
            pad.let_go();
        } else if !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace)) {
            changed |= pad.delete_held();
        }
    }
    changed
}

/// Both release and Escape finish a move already shown on screen. A click that moved nothing
/// is not an edit and should not be saved or added to undo history.
fn finish_held_drag(pad: &mut Pad) -> bool {
    pad.grabbed.take().is_some_and(|(_, was, grab)| grab != Grab::PickOnly && pick::bounds(&pad.drawing, &pad.held) != Some(was))
}

/// How near a corner of the box the pointer has to be to take hold of it.
const HANDLE: f32 = 9.0;
/// A Shapes-tool drag smaller than this, in page points, is a click: it picks up the ink under it
/// rather than laying down a shape too small to see (issue #867).
const SHAPE_CLICK: f32 = 3.0;

/// Draws a page's ink over the page, and takes what the pen does to it. `body` is the
/// rectangle the page's words were drawn in; the ink is kept in that rectangle's own
/// coordinates. `hit` is the part of `body` that may take the pointer, so page chrome such as
/// scroll bars can be left out. Returns true when the ink changed.
pub fn show(
    ui: &mut Ui,
    body: egui::Rect,
    hit: egui::Rect,
    origin: egui::Pos2,
    pad: &mut Pad,
    pen: Pen,
    pressure: f32,
    t: &Tokens,
    zoom: f32,
    modal_owns_keys: bool,
) -> bool {
    use crate::ribbon::Pointer;
    // The eraser's way back is good for the press it was taken in, and no longer.
    if ui.input(|i| i.pointer.primary_pressed() || !i.pointer.primary_down()) {
        pad.before_rub = None;
    }
    let dark_page = crate::theme::luminance(t.editor) < DARK_PAGE;
    // Painting on the layer, not through the ui, so ink outside text remains visible. Cut off
    // where the view ends as well as the page: a scrolled page reaches above the view, and this
    // layer sits above the ribbon.
    let painter = ui.ctx().layer_painter(ui.layer_id()).with_clip_rect(body.intersect(ui.clip_rect()));
    // Draw > Ink Replay (#295): the strokes drawn so far in the replay, and nothing else; the
    // page belongs to the replay until it is closed, so nothing is drawn or picked up.
    if let Some(mut replay) = ui.ctx().data(|d| d.get_temp::<crate::replay::Replay>(replay_id())) {
        pad.drawing_now = None;
        pad.shape_rest.clear();
        pad.let_go();
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        replay.tick(&pad.drawing, dt);
        let (whole, part) = crate::replay::shown(&pad.drawing, replay.at);
        for stroke in pad.drawing.strokes.iter().take(whole).chain(part.iter()) {
            paint_page_stroke(&painter, origin, stroke, zoom, dark_page);
        }
        replay_bar(ui, body, &mut replay, &pad.drawing, t);
        if replay.playing {
            ui.ctx().request_repaint();
        }
        ui.ctx().data_mut(|d| d.insert_temp(replay_id(), replay));
        return false;
    }
    outline_found(ui, &painter, origin, pad, zoom);
    // A finished stroke does not change, so its shape at this zoom is built once and moved to
    // where the page is each frame. Built afresh every frame, the page's ink cost more the more
    // was on it: 2 ms a frame for a page of 260 strokes, more while the pen moved.
    let feather = 1.0 / ui.ctx().pixels_per_point();
    let frame = ui.ctx().cumulative_pass_nr();
    let at = origin.to_vec2();
    // Only ink on or near the screen is built and painted. A full page of handwriting holds
    // thousands of strokes, and handing every one to the painter each frame, to be cut away
    // there, took seconds a frame.
    let seen = painter.clip_rect();
    let near = seen.expand2(egui::vec2(0.0, seen.height()));
    #[cfg(not(target_arch = "wasm32"))]
    let on_card = crate::inkgpu::on(ui.ctx());
    #[cfg(target_arch = "wasm32")]
    let on_card = false;
    #[cfg(not(target_arch = "wasm32"))]
    if on_card {
        paint_on_card(&painter, pad, zoom, feather, dark_page, frame, at, near);
    }
    for stroke in pad.drawing.strokes.iter().filter(|_| !on_card) {
        let key = OutlineKey::of(stroke, zoom, feather, dark_page);
        let kept = pad.outlines.kept.entry(key).or_default();
        // The key sums the points up, and two strokes can sum alike: the points themselves say
        // whether this is the stroke the shape was built from.
        if kept.dabs != stroke.dabs {
            kept.dabs.clone_from(&stroke.dabs);
            kept.reach = reach_of(stroke, zoom, feather);
            kept.shape = None;
        }
        kept.frame = frame;
        if !kept.reach.translate(at).intersects(near) {
            // Scrolled far away: its shape is let go, so memory follows the screen, not the page.
            kept.shape = None;
            continue;
        }
        if let Some(shape) = kept.shape.get_or_insert_with(|| scaled_shape(stroke, zoom, dark_page, feather)) {
            let mut shape = shape.clone();
            shape.translate(at);
            painter.add(shape);
        }
    }
    pad.outlines.let_go(frame, pad.drawing.strokes.len());
    // The stroke being drawn changes every frame: built afresh, with the rest of a shape's lines.
    if let Some(stroke) = &pad.drawing_now {
        for stroke in std::iter::once(stroke).chain(&pad.shape_rest) {
            if let Some(mut shape) = scaled_shape(stroke, zoom, dark_page, feather) {
                shape.translate(at);
                painter.add(shape);
            }
        }
    }

    // A pen or a rubber in the hand means the ink is not being held any more.
    if matches!(pen.pointer, Pointer::Draw | Pointer::Erase) && !pad.held.is_empty() {
        pad.let_go();
    }
    // What is held is outlined wherever the pointer is, so it is plain what a move or a
    // delete would take.
    if !pad.held.is_empty()
        && let Some((x0, y0, x1, y1)) = pick::bounds(&pad.drawing, &pad.held)
    {
        let box_ = egui::Rect::from_min_max(origin + vec2(x0 * zoom, y0 * zoom), origin + vec2(x1 * zoom, y1 * zoom)).expand(3.0);
        painter.rect_stroke(box_, 2.0, egui::Stroke::new(1.0, t.accent), egui::StrokeKind::Outside);
        for corner in [box_.left_top(), box_.right_top(), box_.left_bottom(), box_.right_bottom()] {
            painter.rect_filled(egui::Rect::from_center_size(corner, vec2(7.0, 7.0)), 1.0, t.accent);
        }
    }
    if !pad.loop_now.is_empty() {
        let path: Vec<egui::Pos2> = pad.loop_now.iter().map(|(x, y)| origin + vec2(*x * zoom, *y * zoom)).collect();
        painter.add(egui::Shape::line(path, egui::Stroke::new(1.2, t.accent)));
    }

    // The ruler is drawn whatever is in hand, and handled only while an ink tool owns the
    // page: with the caret or Select as the pointer a press belongs to the words (issue #293).
    if matches!(pen.pointer, Pointer::Write | Pointer::Pick) {
        ruler_frame(ui, &painter, body, origin, zoom, t, false);
    }

    // Draw > Select is OneNote's Select Objects or Type Text: the page answers it as it answers
    // the caret, words, pictures and boxes alike, and a press on a stroke picks that stroke up.
    if matches!(pen.pointer, Pointer::Write | Pointer::Pick) {
        if pen.pointer == Pointer::Pick {
            pick_stroke(ui, hit, origin, pad, zoom);
        }
        // A selection box being drawn: the writing it would take is outlined, so it can be aimed.
        if let Some(shown) = crate::containers::selection_preview(ui.ctx()) {
            let to_ink = |p: egui::Pos2| ((p.x - origin.x) / zoom.max(0.01), (p.y - origin.y) / zoom.max(0.01));
            let (a, b) = (to_ink(shown.min), to_ink(shown.max));
            for i in pick::touching(&pad.drawing, (a.0, a.1, b.0, b.1)) {
                if let Some((x0, y0, x1, y1)) = pick::bounds(&pad.drawing, &[i]) {
                    let r = egui::Rect::from_min_max(origin + vec2(x0 * zoom, y0 * zoom), origin + vec2(x1 * zoom, y1 * zoom)).expand(3.0);
                    painter.rect_stroke(r, 2.0, egui::Stroke::new(1.0, t.accent), egui::StrokeKind::Outside);
                }
            }
        }
        // The tool was put down mid-stroke; keep what was drawn rather than losing it.
        let mut changed = false;
        if let Some(stroke) = pad.drawing_now.take() {
            changed = pad.lay_down(stroke);
        }
        // Ink a selection box picked up can be moved, stretched and deleted in the ordinary
        // pointer too.
        if pad.held.is_empty() {
            ui.data_mut(|d| d.remove::<egui::Rect>(held_area_id()));
        } else {
            changed |= held_in_write(ui, body, origin, pad, zoom, modal_owns_keys, t);
        }
        pad.dirty |= changed;
        pad.edits += u64::from(changed);
        pad.touched |= changed;
        return changed;
    }

    // While a pen is in hand the whole page belongs to it, so this goes on last and over
    // everything: a press must not land in the words underneath and move the caret.
    let layer = ui.id().with("ink-layer");
    // A pen that came down on the page while the caret was the pointer has just picked up a
    // pen (issue #9). Its press began before this layer was here, so egui gave it to whatever
    // was under it last frame: hand it to the layer, so the touch that switched the tool also
    // draws.
    if ui.data_mut(|d| d.remove_temp::<bool>(claim_press_id())).unwrap_or(false) && ui.input(|i| i.pointer.primary_down()) {
        ui.ctx().set_dragged_id(layer);
    }
    let resp = ui.interact(hit, layer, Sense::click_and_drag());
    // A press on the ruler moves or turns it, and draws nothing.
    if ruler_frame(ui, &painter, body, origin, zoom, t, matches!(pen.pointer, Pointer::Draw | Pointer::Shape(_))) {
        return false;
    }
    if pen.pointer == Pointer::Laser {
        laser(ui, &painter, body, origin, zoom, resp.is_pointer_button_down_on());
        return false;
    }
    if let Pointer::Eyedropper(tool) = pen.pointer {
        eyedropper(ui, &painter, body, origin, zoom, pad, tool, resp.clicked(), t);
        return false;
    }
    ui.ctx().set_cursor_icon(match pen.pointer {
        Pointer::Erase => egui::CursorIcon::NotAllowed,
        // The page itself moves under the hand (the window does the moving, `app.rs`).
        Pointer::Pan if resp.is_pointer_button_down_on() => egui::CursorIcon::Grabbing,
        Pointer::Pan => egui::CursorIcon::Grab,
        _ => egui::CursorIcon::Crosshair,
    });

    // The eraser shows how far it reaches, so the size picked is seen where it works (#545).
    if pen.pointer == Pointer::Erase
        && let Some(p) = ui.ctx().pointer_hover_pos().filter(|p| body.contains(*p))
    {
        let r = pen.eraser.radius(pen.width) * zoom;
        let colour = ui.visuals().text_color().gamma_multiply(0.6);
        painter.circle_stroke(p, r.max(1.5), egui::Stroke::new(1.0, colour));
    }
    // Ink the lasso holds is moved, stretched and deleted as in Select (issues #664, #715): its box
    // and its Delete take the pointer over the ink layer, and a press anywhere else draws a new loop.
    let mut held_changed = false;
    if pen.pointer == Pointer::Lasso && pad.loop_now.is_empty() {
        if pad.held.is_empty() {
            ui.data_mut(|d| d.remove::<egui::Rect>(held_area_id()));
        } else {
            held_changed = held_in_write(ui, body, origin, pad, zoom, modal_owns_keys, t);
        }
    }
    // Not egui's drag, which only begins once the pointer has travelled far enough: a pen
    // put down and lifted in one place is a dot, and a dot is ink.
    let down = resp.is_pointer_button_down_on();
    let at = ui.ctx().pointer_interact_pos().filter(|p| body.contains(*p)).map(|p| ((p.x - origin.x) / zoom, (p.y - origin.y) / zoom));
    let mut changed = held_changed;
    match pen.pointer {
        Pointer::Erase => {
            if let Some((x, y)) = at.filter(|_| down) {
                if pad.before_rub.is_none() {
                    pad.before_rub = Some(pad.drawing.strokes.clone());
                }
                let radius = pen.eraser.radius(pen.width);
                changed = match pen.eraser {
                    Eraser::Stroke => pad.drawing.erase_at(x, y, radius) > 0,
                    _ => pad.drawing.erase_points_at(x, y, radius),
                };
            }
        }
        Pointer::Draw => {
            if down && pad.drawing_now.is_none() {
                pad.drawing_now = Some(pen.stroke());
                // Begun just outside one of the ruler's edges: the stroke is laid along it.
                let edge = match (ruler(ui.ctx()), at) {
                    (Some(RulerState::Placed(r)), Some((x, y))) => r.edge_near(x, y, notecraft_ink::ruler::REACH / zoom.max(0.25)),
                    _ => None,
                };
                ui.ctx().data_mut(|d| match edge {
                    Some(e) => {
                        d.insert_temp(ruler_edge_id(), e);
                    }
                    None => {
                        d.remove::<notecraft_ink::ruler::Edge>(ruler_edge_id());
                    }
                });
            }
            if let Some(stroke) = pad.drawing_now.as_mut() {
                // Every movement the pointer made this frame, not only where it ended: a pen
                // reports far more often than the window draws, and one point a frame turned a
                // quick curve into straight lines. Each keeps the force of the touch reported
                // just before it (a pen's pressure), or the frame's pressure for a mouse. The
                // frame the pen is lifted in still counts the movements made before it lifted.
                let moves = frame_moves(ui, body, origin, zoom, pressure);
                for (x, y, force) in &moves {
                    let (x, y) = along_ruler(ui.ctx(), *x, *y, pen.width);
                    stroke.add(Dab::new(x, y, *force));
                }
                // A pen put down and held still moves nowhere: where it rests is the point.
                if let Some((x, y)) = at.filter(|_| down && moves.is_empty()) {
                    let (x, y) = along_ruler(ui.ctx(), x, y, pen.width);
                    stroke.add(Dab::new(x, y, pressure));
                }
                // The stroke is painted as it grows, so the line follows the pen rather than
                // appearing when it is lifted.
                ui.ctx().request_repaint();
            }
            // Lifted: the hand's tremor is taken out before the stroke is kept (#44).
            if !down && let Some(stroke) = pad.drawing_now.take() {
                let hand = stroke.settled();
                // Automatic Shapes (#294): not for a stroke laid along the ruler, which is
                // straight already, and only when the stroke is plainly a shape.
                let along_ruler = ui.ctx().data(|d| d.get_temp::<notecraft_ink::ruler::Edge>(ruler_edge_id())).is_some();
                // The scratch-out gesture (#569), when it is on: a zigzag over ink rubs that ink out
                // and leaves no stroke of its own, as one step for undo. Over no ink, or not
                // plainly a scratch, it is a stroke like any other.
                let scratched = if pen.scratch_out && !along_ruler && notecraft_ink::scratch::is_scratch(&hand) {
                    notecraft_ink::scratch::scratched(&pad.drawing, &hand)
                } else {
                    Vec::new()
                };
                let shape = if pen.auto_shapes && !along_ruler && scratched.is_empty() { notecraft_ink::recognise::recognise(&hand) } else { None };
                if !scratched.is_empty() {
                    pick::remove(&mut pad.drawing, &scratched);
                    // Places held before are places in the strokes as they were.
                    pad.held.clear();
                    changed = true;
                } else {
                    changed = match shape {
                        Some(shape) => {
                            let clean = notecraft_ink::recognise::redraw(&hand, shape);
                            pad.add_recognised(hand, clean, shape.id())
                        }
                        None => keep_drawn(&mut pad.drawing, hand),
                    };
                }
            }
        }
        Pointer::Shape(shape) => {
            // The drag gives the two corners the shape is drawn between: it follows the
            // pointer while the button is down, and is laid down when it is let go.
            if down {
                if let Some((x, y)) = at {
                    let from = *pad.shape_from.get_or_insert((x, y));
                    pad.shape_spread = (x - from.0).abs().max((y - from.1).abs());
                    let mut lines = notecraft_ink::shapes::strokes(shape, from, (x, y), 0.6).into_iter().map(|line| {
                        let mut stroke = pen.stroke();
                        // An edge a solid hides is always dashed, whatever the pen draws.
                        if line.hidden {
                            stroke.line = LineType::Dashed;
                        }
                        // An axis has its own colour: x red, y green, z blue.
                        if let Some(colour) = line.colour {
                            stroke.colour = colour;
                        }
                        for dab in line.dabs {
                            stroke.add(dab);
                        }
                        stroke
                    });
                    // A drag too short for any line still holds the place of a shape, so the
                    // click that ends it can pick up the ink under it.
                    pad.drawing_now = Some(lines.next().unwrap_or_else(|| pen.stroke()));
                    pad.shape_rest = lines.collect();
                    ui.ctx().request_repaint();
                }
            } else {
                let from = pad.shape_from.take();
                let spread = std::mem::take(&mut pad.shape_spread);
                if let Some(stroke) = pad.drawing_now.take() {
                    // A click that drags out no shape picks up the ink under it instead, so a
                    // shape just drawn can be selected and restyled without changing tools; a
                    // click on bare page leaves no dot behind (issue #867).
                    if spread < SHAPE_CLICK {
                        pad.shape_rest.clear();
                        crate::containers::let_go_of_selection(ui.ctx());
                        if let Some(i) = from.and_then(|(x, y)| pick::at(&pad.drawing, x, y, 4.0)) {
                            let (_, whole_ink) = notecraft_model::group::expand(&[], &pad.stroke_groups(), &[], &[i]);
                            pad.held = whole_ink;
                        } else {
                            pad.held.clear();
                        }
                    } else {
                        changed = pad.lay_down(stroke);
                    }
                }
            }
        }
        Pointer::Lasso => {
            if down {
                if let Some((x, y)) = at {
                    // Only every few points: a loop of every frame's position is far more
                    // than a ray-casting test needs, and it is thrown away at the end.
                    if pad.loop_now.last().is_none_or(|(lx, ly)| (lx - x).hypot(ly - y) > 2.0) {
                        pad.loop_now.push((x, y));
                    }
                    ui.ctx().request_repaint();
                }
            } else if !pad.loop_now.is_empty() {
                let loop_ = std::mem::take(&mut pad.loop_now);
                // A new lasso replaces the old selection, including its boxes, before
                // the page widens the result to the groups actually touched by the lasso.
                crate::containers::let_go_of_selection(ui.ctx());
                pad.held = pick::inside(&pad.drawing, &loop_);
            }
        }
        // Write and Pick were answered above, with the page.
        Pointer::Write | Pointer::Pick | Pointer::Pan | Pointer::Laser | Pointer::Eyedropper(_) => {}
    }
    // Delete throws away whatever is held, unless the keyboard belongs to a dialog.
    if !modal_owns_keys && !pad.held.is_empty() && ui.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace)) {
        changed |= pad.delete_held();
    }
    pad.dirty |= changed;
    pad.edits += u64::from(changed);
    pad.touched |= changed;
    changed
}

/// Draw > Select moves ink when pressed directly on a stroke, even at an endpoint of a held
/// stroke. Away from the stroke, the held box's handles can still stretch the selection.
fn pick_stroke(ui: &mut Ui, hit: egui::Rect, origin: egui::Pos2, pad: &mut Pad, zoom: f32) {
    let z = zoom.max(0.01);
    let to_ink = |p: egui::Pos2| ((p.x - origin.x) / z, (p.y - origin.y) / z);
    let ctx = ui.ctx().clone();
    // The held box as the page puts it this frame, not as the last frame left it: a page that
    // scrolls in the frame of the press has moved it.
    let held_now = held_box(pad, origin, z).map(|r| r.expand(HANDLE / 2.0));
    let over_held = |p: egui::Pos2| held_now.is_some_and(|r| r.contains(p));
    let on_page = |p: egui::Pos2| hit.contains(p) && on_page_layer(&ctx, p);
    if let Some(p) = ctx.pointer_hover_pos().filter(|p| on_page(*p) && !over_held(*p)) {
        let (x, y) = to_ink(p);
        if pick::at(&pad.drawing, x, y, 3.0).is_some() {
            ctx.set_cursor_icon(egui::CursorIcon::Grab);
        }
    }
    let pressed = ui.input(|i| i.pointer.primary_pressed().then(|| i.pointer.press_origin()).flatten());
    let ctrl = ctrl_press(ui);
    let Some(p) = pressed.filter(|p| on_page(*p)) else { return };
    let (x, y) = to_ink(p);
    let Some(i) = pick::at(&pad.drawing, x, y, 3.0) else { return };
    // Leave Ctrl-click inside the held box to its toggle handler. A normal press on a
    // held stroke moves the whole group, even when the endpoint is near a resize handle.
    if over_held(p) {
        if ctrl || !pad.held.contains(&i) {
            return;
        }
    } else if ctrl {
        if !pad.held.contains(&i) {
            pad.held.push(i);
        }
    } else {
        // A press on a stroke alone selects that stroke alone, as a press on a picture lets go
        // of the ink: Delete then takes only the stroke, not a picture or box still selected.
        pad.held = vec![i];
        crate::containers::let_go_of_selection(&ctx);
        pad.minimum_box_shift = None;
    }
    let (_, whole_ink) = notecraft_model::group::expand(&[], &pad.stroke_groups(), &[], &pad.held);
    pad.held = whole_ink;
    if let Some(b) = pick::bounds(&pad.drawing, &pad.held) {
        let grab = if ctrl { Grab::PickOnly } else { Grab::Move };
        pad.grabbed = Some((p, b, grab));
    }
    // The press is the held ink's from its first frame, so the words under the stroke do not
    // take it, and Delete reaches the ink rather than a line that had the caret.
    ctx.set_dragged_id(ui.id().with("ink-held"));
    ctx.memory_mut(|m| {
        if let Some(focused) = m.focused() {
            m.surrender_focus(focused);
        }
    });
}

/// The corner of `box_` the pointer has hold of, if it is near one. The two flags say
/// which way that corner moves: right, and down.
fn grab_corner(box_: egui::Rect, at: egui::Pos2) -> Option<Grab> {
    let near = |c: egui::Pos2| (c.x - at.x).abs() <= HANDLE && (c.y - at.y).abs() <= HANDLE;
    if near(box_.right_bottom()) {
        return Some(Grab::Corner(true, true));
    }
    if near(box_.left_bottom()) {
        return Some(Grab::Corner(false, true));
    }
    if near(box_.right_top()) {
        return Some(Grab::Corner(true, false));
    }
    if near(box_.left_top()) {
        return Some(Grab::Corner(false, false));
    }
    None
}

/// One stroke, as triangles between the two edges of its ribbon, with a round cap at each
/// end. The edges are the ones the saved outline is built from, so the screen and the file
/// show the same shape.
/// A page darker than this (relative luminance) shows dark ink light.
pub(crate) const DARK_PAGE: f32 = 0.2;

/// The colour a stroke is drawn in. On a dark page, ink that is dark and has no real colour
/// (black, the dark greys) is drawn as its light opposite, as OneNote's dark mode does, so the
/// default black pen reads (issue #317). The saved colour is untouched: the same stroke is black
/// again on a light page and in the SVG. Coloured ink keeps its colour.
fn eyedropper_id() -> egui::Id {
    egui::Id::new("eyedropper-picked")
}

/// The colour the eyedropper took this frame, for the rack tool it belongs to, once.
pub fn take_eyedropped(ctx: &egui::Context) -> Option<(usize, Rgb)> {
    ctx.data_mut(|d| d.remove_temp::<(usize, Rgb)>(eyedropper_id()))
}

/// The colour of the ink at a point on the page, in page points: the stroke drawn last that
/// passes within a few points of it. Its saved colour, not the one a dark page shows it in.
pub fn colour_at(drawing: &Drawing, x: f32, y: f32) -> Option<Rgb> {
    pick::at(drawing, x, y, 3.0).and_then(|i| drawing.strokes.get(i)).map(|s| s.colour)
}

/// The Eyedropper (issue #290): a cross-hair over the page and, beside it, a swatch of the
/// colour of the ink under it, with its hex, or a note that there is no ink there. A click on
/// ink gives `tool` that colour; a click on nothing changes nothing. Escape (in `app.rs`) puts
/// it down with the tool as it was.
#[allow(clippy::too_many_arguments)]
fn eyedropper(ui: &Ui, painter: &egui::Painter, body: egui::Rect, origin: egui::Pos2, zoom: f32, pad: &Pad, tool: usize, clicked: bool, t: &Tokens) {
    let Some(p) = ui.ctx().pointer_hover_pos().filter(|p| body.contains(*p)) else { return };
    ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    let under = colour_at(&pad.drawing, (p.x - origin.x) / zoom, (p.y - origin.y) / zoom);
    let at = p + vec2(16.0, 16.0);
    let font = egui::FontId::proportional(11.5);
    let (fill, text) = match under {
        Some(c) => (Some(egui::Color32::from_rgb(c.0, c.1, c.2)), c.hex()),
        None => (None, crate::tl_id!("ui.no_ink_here").to_string()),
    };
    let label = painter.layout_no_wrap(text, font, t.text);
    let card = egui::Rect::from_min_size(at, vec2(30.0 + label.size().x + 10.0, 26.0));
    painter.rect_filled(card, 5.0, t.panel);
    painter.rect_stroke(card, 5.0, egui::Stroke::new(1.0, t.container_border), egui::StrokeKind::Inside);
    let swatch = egui::Rect::from_min_size(card.min + vec2(5.0, 5.0), vec2(16.0, 16.0));
    if let Some(c) = fill {
        painter.rect_filled(swatch, 3.0, c);
    } else {
        painter.rect_stroke(swatch, 3.0, egui::Stroke::new(1.0, t.muted), egui::StrokeKind::Inside);
        painter.line_segment([swatch.left_bottom(), swatch.right_top()], egui::Stroke::new(1.0, t.muted));
    }
    painter.galley(egui::pos2(swatch.max.x + 6.0, card.center().y - label.size().y / 2.0), label, t.text);
    if clicked && let Some(c) = under {
        ui.ctx().data_mut(|d| d.insert_temp(eyedropper_id(), (tool, c)));
    }
    ui.ctx().request_repaint();
}

/// The laser pointer's red, bright enough to be seen on a light page and a dark one.
pub const LASER: egui::Color32 = egui::Color32::from_rgb(235, 30, 45);

/// How long a laser trail takes to fade, in seconds.
pub const LASER_FADE: f64 = 0.8;

fn replay_id() -> egui::Id {
    egui::Id::new("ink-replay")
}

fn replay_closed_id() -> egui::Id {
    egui::Id::new("ink-replay-closed")
}

/// Starts Draw > Ink Replay from the beginning, or stops it (issue #295).
pub fn set_replay(ctx: &egui::Context, on: bool) {
    let running = ctx.data(|d| d.get_temp::<crate::replay::Replay>(replay_id())).is_some();
    if running == on {
        return;
    }
    ctx.data_mut(|d| {
        if on {
            d.insert_temp(replay_id(), crate::replay::Replay::default());
        } else {
            d.remove::<crate::replay::Replay>(replay_id());
        }
    });
}

/// The replay in progress, if there is one.
pub fn replay(ctx: &egui::Context) -> Option<crate::replay::Replay> {
    ctx.data(|d| d.get_temp::<crate::replay::Replay>(replay_id()))
}

/// Whether the replay's own Close (or Escape) was used since this was last asked.
pub fn take_replay_closed(ctx: &egui::Context) -> bool {
    ctx.data_mut(|d| d.remove_temp::<bool>(replay_closed_id())).unwrap_or(false)
}

/// The replay's controls, along the bottom of the page.
fn replay_bar(ui: &Ui, body: egui::Rect, replay: &mut crate::replay::Replay, drawing: &Drawing, t: &Tokens) {
    let mut close = ui.input(|i| i.key_pressed(egui::Key::Escape));
    if ui.input(|i| i.key_pressed(egui::Key::Space)) {
        replay.toggle(drawing);
    }
    let at = egui::pos2(body.center().x, body.max.y.min(ui.clip_rect().max.y) - 16.0);
    egui::Area::new(egui::Id::new("ink-replay-bar")).order(egui::Order::Foreground).pivot(egui::Align2::CENTER_BOTTOM).fixed_pos(at).show(
        ui.ctx(),
        |ui| {
            egui::Frame::NONE
                .fill(t.panel)
                .stroke(egui::Stroke::new(1.0, t.container_border))
                .corner_radius(6.0)
                .inner_margin(egui::Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(crate::tl_id!("ui.ink_replay_title")).strong().color(t.strong));
                        if ui.button(crate::tl_id!("ui.replay_restart")).clicked() {
                            replay.restart();
                        }
                        if ui.button(crate::tl_id!("ui.replay_previous")).on_hover_text(crate::tl_id!("ui.replay_previous_tip")).clicked() {
                            replay.previous(drawing);
                        }
                        let (label, tip) = if replay.playing {
                            (crate::tl_id!("ui.replay_pause"), crate::tl_id!("ui.replay_pause_tip"))
                        } else {
                            (crate::tl_id!("ui.replay_play"), crate::tl_id!("ui.replay_play_tip"))
                        };
                        if ui.button(label).on_hover_text(tip).clicked() {
                            replay.toggle(drawing);
                        }
                        if ui.button(crate::tl_id!("ui.replay_next")).on_hover_text(crate::tl_id!("ui.replay_next_tip")).clicked() {
                            replay.next(drawing);
                        }
                        let speed = crate::i18n::format_message_id("ui.replay_speed", &[("speed", &format!("{}", replay.speed))]);
                        if ui.button(speed).on_hover_text(crate::tl_id!("ui.replay_speed_tip")).clicked() {
                            replay.faster();
                        }
                        let (whole, _) = crate::replay::shown(drawing, replay.at);
                        let count = crate::i18n::format_message_id(
                            "ui.replay_count",
                            &[("shown", &whole.to_string()), ("total", &drawing.strokes.len().to_string())],
                        );
                        ui.label(egui::RichText::new(count).color(t.muted));
                        if ui.button(crate::tl_id!("ui.reader_close")).on_hover_text(crate::tl_id!("ui.replay_close_tip")).clicked() {
                            close = true;
                        }
                    });
                    ui.label(egui::RichText::new(crate::tl_id!("ui.replay_order_note")).size(11.0).color(t.muted));
                });
        },
    );
    if close {
        ui.ctx().data_mut(|d| d.insert_temp(replay_closed_id(), true));
    }
}

fn ruler_id() -> egui::Id {
    egui::Id::new("ink-ruler")
}

fn ruler_grab_id() -> egui::Id {
    egui::Id::new("ink-ruler-grab")
}

fn ruler_edge_id() -> egui::Id {
    egui::Id::new("ink-ruler-edge")
}

/// What a press on the ruler took hold of (issue #293).
#[derive(Clone, Copy, Debug, PartialEq)]
enum RulerGrab {
    /// The ruler itself, this far (page points) from where the press landed.
    Move(f32, f32),
    /// Its round handle, which turns it about its middle.
    Turn,
}

/// Draw > Ruler's state (issue #293): whether it is on, and once it has been drawn, where it
/// lies. Kept in the window's memory, never in the page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RulerState {
    /// Turned on, but not yet placed: the next frame puts it in the middle of the view.
    Unplaced,
    Placed(notecraft_ink::ruler::Ruler),
}

/// The ruler, if it is out.
pub fn ruler(ctx: &egui::Context) -> Option<RulerState> {
    ctx.data(|d| d.get_temp::<RulerState>(ruler_id()))
}

/// Puts the ruler out or away, as the window's Draw > Ruler button says (issue #293). Putting
/// it out again after it was put away places it afresh in the middle of the view.
pub fn set_ruler(ctx: &egui::Context, on: bool) {
    if ruler(ctx).is_some() == on {
        return;
    }
    ctx.data_mut(|d| {
        if on {
            d.insert_temp(ruler_id(), RulerState::Unplaced);
        } else {
            d.remove::<RulerState>(ruler_id());
        }
        d.remove::<RulerGrab>(ruler_grab_id());
        d.remove::<notecraft_ink::ruler::Edge>(ruler_edge_id());
    });
}

/// Paints the ruler at `ruler`, with its scale, the angle and the turning handle.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn paint_ruler(painter: &egui::Painter, origin: egui::Pos2, zoom: f32, ruler: &notecraft_ink::ruler::Ruler, t: &Tokens) {
    use notecraft_ink::ruler::{HANDLE_R, LENGTH, WIDTH};
    let put = |(x, y): (f32, f32)| origin + vec2(x * zoom, y * zoom);
    let corners: Vec<egui::Pos2> = ruler.corners().into_iter().map(put).collect();
    let body = crate::theme::mix(t.panel, t.text, 0.08).gamma_multiply(0.86);
    painter.add(egui::Shape::convex_polygon(corners, body, egui::Stroke::new(1.0, crate::theme::mix(t.panel, t.text, 0.55))));
    // A scale in centimetres along both edges: a long mark each centimetre, a short one
    // each half.
    let cm = 72.0 / 2.54;
    let marks = (LENGTH / cm * 2.0) as i32;
    let ink = crate::theme::mix(t.panel, t.text, 0.75);
    for i in 0..=marks {
        let along = -LENGTH / 2.0 + i as f32 * cm / 2.0;
        if along > LENGTH / 2.0 {
            break;
        }
        let long = i % 2 == 0;
        let depth = if long { 9.0 } else { 5.0 };
        for (edge, inward) in [(-WIDTH / 2.0, 1.0), (WIDTH / 2.0, -1.0)] {
            painter.line_segment([put(ruler.to_page(along, edge)), put(ruler.to_page(along, edge + inward * depth))], egui::Stroke::new(1.0, ink));
        }
    }
    // The angle, in the middle, turned with the ruler so it reads along it.
    let label = format!("{}\u{b0}", ruler.shown_degrees());
    let galley = painter.layout_no_wrap(label, egui::FontId::proportional((13.0 * zoom).clamp(9.0, 22.0)), t.text);
    let size = galley.size();
    let angle = ruler.angle.to_radians();
    let centre = put((ruler.x, ruler.y));
    let rot = egui::emath::Rot2::from_angle(angle);
    let at = centre - rot * (size / 2.0);
    painter.add(egui::epaint::TextShape::new(at, galley, t.text).with_angle(angle));
    let (hx, hy) = ruler.handle();
    painter.circle(put((hx, hy)), HANDLE_R * zoom, t.accent.gamma_multiply(0.35), egui::Stroke::new(1.5, t.accent));
}

/// The ruler's part of a frame while an ink tool is in hand (issue #293). Returns true when
/// the ruler took the pointer this frame (it is being moved or turned), so nothing draws.
fn ruler_frame(ui: &Ui, painter: &egui::Painter, body: egui::Rect, origin: egui::Pos2, zoom: f32, t: &Tokens, owns_pointer: bool) -> bool {
    use notecraft_ink::ruler::Ruler;
    let Some(state) = ruler(ui.ctx()) else { return false };
    let zoom = zoom.max(0.01);
    let to_page = |p: egui::Pos2| ((p.x - origin.x) / zoom, (p.y - origin.y) / zoom);
    let mut placed = match state {
        RulerState::Placed(r) => r,
        RulerState::Unplaced => {
            let (x, y) = to_page(body.center());
            Ruler::at(x, y)
        }
    };
    let mut took = false;
    if owns_pointer {
        let (pressed, down, at) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.interact_pos()));
        let at = at.filter(|p| body.contains(*p)).map(to_page);
        if pressed && let Some((x, y)) = at {
            let grab = if placed.on_handle(x, y) {
                Some(RulerGrab::Turn)
            } else if placed.contains(x, y) {
                Some(RulerGrab::Move(placed.x - x, placed.y - y))
            } else {
                None
            };
            ui.ctx().data_mut(|d| match grab {
                Some(g) => {
                    d.insert_temp(ruler_grab_id(), g);
                }
                None => {
                    d.remove::<RulerGrab>(ruler_grab_id());
                }
            });
        }
        let grab = ui.ctx().data(|d| d.get_temp::<RulerGrab>(ruler_grab_id()));
        if let Some(grab) = grab {
            took = true;
            if down {
                if let Some((x, y)) = at {
                    match grab {
                        RulerGrab::Move(dx, dy) => (placed.x, placed.y) = (x + dx, y + dy),
                        RulerGrab::Turn => placed.point_at(x, y),
                    }
                }
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            } else {
                ui.ctx().data_mut(|d| d.remove::<RulerGrab>(ruler_grab_id()));
            }
        } else if let Some((x, y)) = at.filter(|&(x, y)| placed.contains(x, y)) {
            ui.ctx().set_cursor_icon(if placed.on_handle(x, y) { egui::CursorIcon::Alias } else { egui::CursorIcon::Grab });
        }
        // [ and ] turn it a degree, with Shift fifteen; nothing else uses these keys while
        // an ink tool is in hand.
        let focus_free = ui.ctx().memory(|m| m.focused().is_none());
        if focus_free {
            let turn = ui.input(|i| {
                let step = if i.modifiers.shift { 15.0 } else { 1.0 };
                let mut turn = 0.0;
                if i.key_pressed(egui::Key::OpenBracket) {
                    turn -= step;
                }
                if i.key_pressed(egui::Key::CloseBracket) {
                    turn += step;
                }
                turn
            });
            if turn != 0.0 {
                placed.turn(turn);
            }
        }
    }
    ui.ctx().data_mut(|d| d.insert_temp(ruler_id(), RulerState::Placed(placed)));
    paint_ruler(painter, origin, zoom, &placed, t);
    took
}

/// Where a reading lands with the ruler out: along the edge the stroke began beside, or
/// where the pen is when the stroke did not begin beside it (issue #293).
fn along_ruler(ctx: &egui::Context, x: f32, y: f32, width: f32) -> (f32, f32) {
    let edge = ctx.data(|d| d.get_temp::<notecraft_ink::ruler::Edge>(ruler_edge_id()));
    match (ruler(ctx), edge) {
        (Some(RulerState::Placed(r)), Some(edge)) => r.along(edge, x, y, width),
        _ => (x, y),
    }
}

fn laser_trail_id() -> egui::Id {
    egui::Id::new("laser-trail")
}

/// One place the laser has been: page points from the page's origin, when, and whether it
/// began a new drag (so two drags are not joined by a line).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LaserPoint {
    pub x: f32,
    pub y: f32,
    pub at: f64,
    pub starts: bool,
}

/// Where the laser has been in the last [`LASER_FADE`] seconds. Kept in the window's
/// memory, never in the drawing.
pub fn laser_trail(ctx: &egui::Context) -> Vec<LaserPoint> {
    ctx.data(|d| d.get_temp::<Vec<LaserPoint>>(laser_trail_id())).unwrap_or_default()
}

/// Forgets the trail, when the laser is put down.
pub fn clear_laser(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove_temp::<Vec<LaserPoint>>(laser_trail_id()));
}

/// Draw > Laser Pointer (issue #289): the pointer is a red dot over the page, and while the
/// button is down it leaves a trail that fades within a second. The trail is kept against the
/// page, so it scrolls and zooms with what it points at. Nothing here touches the drawing.
fn laser(ui: &Ui, painter: &egui::Painter, body: egui::Rect, origin: egui::Pos2, zoom: f32, down: bool) {
    let (now, pressed) = ui.input(|i| (i.time, i.pointer.any_pressed()));
    let over = ui.ctx().pointer_hover_pos().filter(|p| body.contains(*p));
    ui.ctx().set_cursor_icon(if over.is_some() { egui::CursorIcon::None } else { egui::CursorIcon::Default });
    let mut trail = laser_trail(ui.ctx());
    trail.retain(|p| now - p.at < LASER_FADE);
    if down && let Some(p) = over {
        let starts = pressed || trail.last().is_none();
        trail.push(LaserPoint { x: (p.x - origin.x) / zoom, y: (p.y - origin.y) / zoom, at: now, starts });
    }
    let put = |x: f32, y: f32| egui::pos2(origin.x + x * zoom, origin.y + y * zoom);
    for pair in trail.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if b.starts {
            continue;
        }
        // Fresh at the pointer, gone at the far end.
        #[allow(clippy::cast_possible_truncation)]
        let left = (1.0 - (now - b.at) / LASER_FADE).clamp(0.0, 1.0) as f32;
        let width = 5.0 * left.max(0.3);
        painter.line_segment([put(a.x, a.y), put(b.x, b.y)], egui::Stroke::new(width, LASER.gamma_multiply(left)));
        painter.circle_filled(put(b.x, b.y), width / 2.0, LASER.gamma_multiply(left));
    }
    if let Some(p) = over {
        painter.circle_filled(p, 9.0, LASER.gamma_multiply(0.25));
        painter.circle_filled(p, 5.0, LASER);
    }
    if !trail.is_empty() {
        ui.ctx().request_repaint();
    }
    ui.ctx().data_mut(|d| d.insert_temp(laser_trail_id(), trail));
}

pub fn shown_colour(colour: Rgb, dark_page: bool) -> Rgb {
    let Rgb(r, g, b) = colour;
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    let neutral_and_dark = hi - lo <= 40 && hi <= 96;
    if dark_page && neutral_and_dark { Rgb(255 - r, 255 - g, 255 - b) } else { colour }
}

pub fn paint_stroke(painter: &egui::Painter, origin: egui::Pos2, stroke: &Stroke) {
    if let Some(shape) = stroke_shape(stroke, origin, 1.0 / painter.ctx().pixels_per_point(), 0.0, 1.0) {
        painter.add(shape);
    }
}

/// Paints `stroke` at `zoom` about `origin`, in its own colour on white paper: what File > Print
/// draws (issue #168).
pub(crate) fn paint_zoomed(painter: &egui::Painter, origin: egui::Pos2, stroke: &Stroke, zoom: f32) {
    paint_page_stroke(painter, origin, stroke, zoom, false);
}

/// Paint a stroke given in page coordinates with the same scale as the live page.
pub(crate) fn paint_page_stroke(painter: &egui::Painter, origin: egui::Pos2, stroke: &Stroke, zoom: f32, dark_page: bool) {
    if let Some(mut shape) = scaled_shape(stroke, zoom, dark_page, 1.0 / painter.ctx().pixels_per_point()) {
        shape.translate(origin.to_vec2());
        painter.add(shape);
    }
}

/// `stroke` scaled to `zoom` and in the colour the page shows it in, as a shape about the page's
/// top left corner. `None` for a stroke with nothing to draw.
fn scaled_shape(stroke: &Stroke, zoom: f32, dark_page: bool, feather: f32) -> Option<egui::Shape> {
    let mut scaled = stroke.clone();
    scaled.colour = shown_colour(scaled.colour, dark_page);
    scaled.width *= zoom;
    scaled.brush_trim = scaled.brush_trim.map(|d| d * zoom);
    for dab in &mut scaled.dabs {
        dab.x *= zoom;
        dab.y *= zoom;
    }
    stroke_shape(&scaled, egui::Pos2::ZERO, feather, SCREEN_STEP, zoom)
}

/// How many lanes a pencil's ink is laid in across its width (issue #793).
const TOOTH_LANES: u32 = 4;
/// The size of the paper's tooth along a pencil stroke, in page points: about one fleck a
/// pixel and a half at 100%, so even a thin pencil line breaks up, and larger when zoomed in.
const TOOTH: f32 = 1.5;

/// How much of a pencil's ink stays at `along`, measured in teeth of the paper from the stroke's
/// start, on lane edge `lane`: from 0.45 to 1, the same for the same place every time, so a
/// stroke never shimmers as it is redrawn.
fn tooth(along: f32, lane: u32) -> f32 {
    let s = along;
    let cell = s.floor();
    let f = s - cell;
    #[allow(clippy::cast_possible_truncation)]
    let i = cell as i64;
    let hash = |n: i64| -> f32 {
        #[allow(clippy::cast_sign_loss)]
        let mut x = (n as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ u64::from(lane).wrapping_mul(0xD6E8_FEB8_6659_FD93);
        x ^= x >> 29;
        x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x ^= x >> 32;
        #[allow(clippy::cast_precision_loss)]
        let v = (x >> 40) as f32 / (1u64 << 24) as f32;
        v
    };
    let (a, b) = (hash(i), hash(i + 1));
    let v = a + (b - a) * f;
    0.45 + 0.55 * v
}

/// How far apart, in screen points, the points of a stroke's curve are when it is drawn at the
/// zoom it is shown at ([`shape::centre_every`]).
const SCREEN_STEP: f32 = 1.0;
/// How far from the line through its neighbours, in screen points, a point of a stroke drawn on
/// the screen may be and still be let go: well under the pixel of soft edge round it.
const SCREEN_THIN: f32 = 0.15;

/// The shape [`paint_stroke`] paints: a ribbon with feathered edges and round caps, or a blob for
/// a stroke of one reading. `feather` is one screen pixel, in points; `step` is how far apart the
/// points of the curve are (the finest the ink crate allows, for nothing finer than that). `zoom`
/// is how much the stroke was scaled by, so a pencil's grain stays the size of the paper's tooth.
fn stroke_shape(stroke: &Stroke, origin: egui::Pos2, feather: f32, step: f32, zoom: f32) -> Option<egui::Shape> {
    #[cfg(test)]
    STROKE_SHAPES.with(|n| n.set(n.get() + 1));
    let colour = egui::Color32::from_rgb(stroke.colour.0, stroke.colour.1, stroke.colour.2).gamma_multiply(stroke.tool.opacity());
    // The middle is worked out once, for the ribbon and for the way its ends face.
    let (line, left, right) = shape::ribbon_every_scaled(stroke, step, zoom);
    if stroke.line == LineType::Solid {
        return ribbon_shape(stroke, origin, feather, step, zoom, colour, (line, left, right));
    }
    // A dashed or dotted line is the same ribbon cut into pieces, so it draws as the file does.
    let shapes: Vec<egui::Shape> = shape::pieces(stroke, &line, &left, &right, zoom)
        .into_iter()
        .filter_map(|piece| ribbon_shape(stroke, origin, feather, step, zoom, colour, piece))
        .collect();
    (!shapes.is_empty()).then_some(egui::Shape::Vec(shapes))
}

/// One stretch of a stroke's ribbon as [`stroke_shape`] paints it: a feathered ribbon with round
/// caps, or a dot for a stretch of one point.
#[allow(clippy::too_many_arguments)]
fn ribbon_shape(
    stroke: &Stroke,
    origin: egui::Pos2,
    feather: f32,
    step: f32,
    zoom: f32,
    colour: egui::Color32,
    (line, mut left, mut right): shape::Piece,
) -> Option<egui::Shape> {
    let put = |x: f32, y: f32| egui::pos2(origin.x + x, origin.y + y);
    // A pencil keeps every point: its grain changes from one to the next (issue #793).
    let pencil = stroke.tool == notecraft_ink::Tool::Pencil;
    if step > 0.0 && line.len() > 2 && !pencil {
        // Drawn at the zoom it is shown at: a point both of whose edges lie within a fraction of a
        // screen point of the edge through the rest is let go. A page of long loops made millions
        // of points, most of them along stretches that are all but straight. Each edge is asked
        // for itself: the middle alone let the outside of a wide nib's sharp turn go flat.
        let edge = |side: &[(f32, f32)]| notecraft_ink::thin::keep(&side.iter().map(|(x, y)| [*x, *y, 0.0]).collect::<Vec<_>>(), SCREEN_THIN);
        let keep: Vec<bool> = edge(&left).into_iter().zip(edge(&right)).map(|(a, b)| a || b).collect();
        let mut kept = keep.iter();
        left.retain(|_| kept.next().copied().unwrap_or(true));
        let mut kept = keep.iter();
        right.retain(|_| kept.next().copied().unwrap_or(true));
    }
    if left.len() < 2 {
        // A stationary press has no ribbon; use the dot from the shared centre. A dot of a dotted
        // line is as wide as the ribbon is there.
        let dot = |d: &Dab| match (stroke.line, left.first(), right.first()) {
            (LineType::Solid, _, _) | (_, None, _) | (_, _, None) => shape::width_at_scale(stroke, d.pressure, zoom) / 2.0,
            (_, Some(l), Some(r)) => (l.0 - r.0).hypot(l.1 - r.1) / 2.0,
        };
        return line.first().map(|d| egui::Shape::circle_filled(put(d.x, d.y), dot(d), colour));
    }
    // egui smooths the edges of the shapes it builds itself, but not of a mesh: a ribbon of bare
    // triangles has hard, stair-stepped edges. So each edge gets a fringe one screen pixel wide
    // that fades from the ink to nothing, the way egui feathers its own lines: the ink edge sits
    // half a pixel inside the outline and the faded edge half a pixel outside.
    let clear = egui::Color32::TRANSPARENT;
    let mut mesh = egui::Mesh::default();
    let mut across = egui::vec2(0.0, 1.0);
    // A pencil's ink is laid in lanes along the stroke, each lighter or darker by the paper's
    // tooth, so graphite shows its grain inside the line and not only at its edge (issue #793).
    // Other tools lay one even band between the edges.
    let lanes = if pencil { TOOTH_LANES } else { 1 };
    let per_row = lanes + 3;
    let mut along = 0.0;
    let mut last_mid: Option<egui::Pos2> = None;
    for (l, r) in left.iter().zip(&right) {
        let (l, r) = (put(l.0, l.1), put(r.0, r.1));
        // From the right edge to the left; a point of no width keeps the last direction.
        if let Some(d) = Some(l - r).filter(|d| d.length() > 1e-4) {
            across = d.normalized();
        }
        let mid = l + (r - l) / 2.0;
        along += last_mid.map_or(0.0, |m| m.distance(mid));
        last_mid = Some(mid);
        let half = across * (feather / 2.0);
        let (inner_l, inner_r) = (l - half, r + half);
        mesh.colored_vertex(l + half, clear);
        for k in 0..=lanes {
            #[allow(clippy::cast_precision_loss)]
            let t = k as f32 / lanes as f32;
            let tint = if pencil { colour.gamma_multiply(tooth(along / (TOOTH * zoom.max(0.01)), k)) } else { colour };
            mesh.colored_vertex(inner_l + (inner_r - inner_l) * t, tint);
        }
        mesh.colored_vertex(r - half, clear);
    }
    #[allow(clippy::cast_possible_truncation)]
    for i in 0..(left.len() as u32 - 1) {
        let (a, b) = (i * per_row, (i + 1) * per_row);
        // Left fringe, the ink between the edges lane by lane, right fringe.
        for k in 0..(per_row - 1) {
            mesh.add_triangle(a + k, a + k + 1, b + k);
            mesh.add_triangle(a + k + 1, b + k, b + k + 1);
        }
    }
    // Only the outward halves belong to the caps. Full circles would paint translucent
    // ink twice over the ribbon's ends, leaving darker patches within one highlighter stroke.
    // Facing the way the edges arrive, read over the same reach as `shape::sides` (#44).
    // Each cap is as wide as the ribbon ends, which a nib may have thinned (#745): a brush's
    // point stays a point rather than growing a round blob.
    let end = |l: Option<&(f32, f32)>, r: Option<&(f32, f32)>| l.zip(r).map_or(0.0, |(l, r)| (l.0 - r.0).hypot(l.1 - r.1) / 2.0);
    let (r_first, r_last) = (end(left.first(), right.first()), end(left.last(), right.last()));
    let reach = shape::heading_reach_every(stroke, step).min(line.len().saturating_sub(1)).max(1);
    if let (Some(first), Some(next)) = (line.first(), line.get(reach)) {
        round_cap(&mut mesh, put(first.x, first.y), vec2(first.x - next.x, first.y - next.y), vec2(-1.0, 0.0), r_first, feather, colour);
    }
    if let (Some(before), Some(last)) = (line.len().checked_sub(1 + reach).and_then(|i| line.get(i)), line.last()) {
        round_cap(&mut mesh, put(last.x, last.y), vec2(last.x - before.x, last.y - before.y), vec2(1.0, 0.0), r_last, feather, colour);
    }
    Some(egui::Shape::mesh(mesh))
}

/// The strokes of a page as last painted, by what decides their shape, with the frame each was
/// last painted in.
#[derive(Clone, Debug, Default)]
struct Outlines {
    kept: std::collections::HashMap<OutlineKey, Outline>,
    /// The page's name on the graphics card; 0 until first drawn there.
    page: u64,
    /// The finished strokes in runs, when the graphics card draws them.
    runs: Vec<RunOfStrokes>,
    /// The edge and page colour the runs were built for.
    style: Option<(u32, bool)>,
    /// The zoom last painted at, and when it was first painted at it.
    zoom: Option<u32>,
    zoom_since: Option<std::time::Instant>,
}

/// Paints the finished strokes through the graphics card ([`crate::inkgpu`]): run by run, each
/// run's triangles built and sent once, and only the runs on or near the screen drawn.
///
/// Zooming does not rebuild anything at once. While the zoom is changing, each run is drawn
/// stretched from the zoom it was built at, which costs the graphics card nothing; once the zoom
/// has held still for `SETTLE`, runs are built again at the new zoom, a few a frame, so the
/// edges are sharp again without a frame that stalls. Zoomed out, a stroke keeps fewer of its
/// readings: detail finer than a pixel cannot be seen.
#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::too_many_arguments)]
fn paint_on_card(painter: &egui::Painter, pad: &mut Pad, zoom: f32, feather: f32, dark_page: bool, frame: u64, at: egui::Vec2, near: egui::Rect) {
    use crate::inkgpu::{Draw, RUN, fresh_id, mesh_of};
    /// How long the zoom must hold still before runs are built again at it.
    const SETTLE: std::time::Duration = std::time::Duration::from_millis(120);
    /// How long a frame may spend building runs again at a new zoom.
    const BUDGET: std::time::Duration = std::time::Duration::from_millis(6);
    let start = std::time::Instant::now();
    let outlines = &mut pad.outlines;
    if outlines.page == 0 {
        outlines.page = fresh_id();
    }
    let style = (feather.to_bits(), dark_page);
    if outlines.style != Some(style) {
        outlines.runs.clear();
        outlines.style = Some(style);
    }
    if outlines.zoom != Some(zoom.to_bits()) {
        outlines.zoom = Some(zoom.to_bits());
        outlines.zoom_since = Some(start);
    }
    let settled = outlines.zoom_since.is_none_or(|since| start.duration_since(since) >= SETTLE);
    let strokes = &pad.drawing.strokes;
    outlines.runs.truncate(strokes.len().div_ceil(RUN));
    let pixels_per_point = painter.ctx().pixels_per_point();
    let mut draw = Vec::new();
    // Runs left to build in a later frame, and runs waiting for the zoom to settle.
    let (mut behind, mut unsettled) = (false, false);
    let seen = painter.clip_rect();
    for (i, part) in strokes.chunks(RUN).enumerate() {
        if outlines.runs.len() <= i {
            outlines.runs.push(RunOfStrokes::default());
        }
        let Some(run) = outlines.runs.get_mut(i) else { continue };
        if run.strokes.as_slice() != part {
            run.strokes = part.to_vec();
            // In page points, so it holds at every zoom.
            run.reach = part.iter().map(|s| reach_of(s, 1.0, feather)).fold(egui::Rect::NOTHING, |a, b| a.union(b));
            run.mesh = None;
        }
        let reach = egui::Rect::from_min_max((run.reach.min.to_vec2() * zoom).to_pos2(), (run.reach.max.to_vec2() * zoom).to_pos2());
        if !reach.translate(at).intersects(near) {
            // Far off the screen: its triangles are let go, here and on the graphics card.
            run.mesh = None;
            continue;
        }
        // What is on the screen is built now, whatever it costs: left out, it would be missing.
        // The rest, the runs just off the screen and those built at another zoom, are built
        // while the frame has time, and the frames after build the rest.
        let rezoom = run.mesh.is_some() && run.zoom.to_bits() != zoom.to_bits();
        let missing = run.mesh.is_none();
        let in_time = start.elapsed() < BUDGET;
        let build = (missing && (in_time || reach.translate(at).intersects(seen))) || (rezoom && settled && in_time);
        if !build {
            if missing || (rezoom && settled) {
                behind = true;
            } else if rezoom {
                unsettled = true;
            }
        } else {
            // Each stroke's shape comes from the same store the painter path keeps, so a run
            // rebuilt because one stroke in it moved builds only that stroke again.
            let mut shapes = Vec::with_capacity(part.len());
            for stroke in part {
                let kept = outlines.kept.entry(OutlineKey::of(stroke, zoom, feather, dark_page)).or_default();
                if kept.dabs != stroke.dabs {
                    kept.dabs.clone_from(&stroke.dabs);
                    kept.reach = reach_of(stroke, zoom, feather);
                    kept.shape = None;
                }
                kept.frame = frame;
                if let Some(shape) = kept.shape.get_or_insert_with(|| scaled_shape(&fewer_readings(stroke, zoom), zoom, dark_page, feather)) {
                    shapes.push(shape.clone());
                }
            }
            run.mesh = Some((fresh_id(), std::sync::Arc::new(mesh_of(shapes.iter(), pixels_per_point))));
            run.zoom = zoom;
        }
        if let Some((id, mesh)) = &run.mesh {
            draw.push((*id, std::sync::Arc::clone(mesh), zoom / run.zoom));
        }
    }
    // Come back straight away to build the rest, or when the zoom has settled.
    if behind {
        painter.ctx().request_repaint();
    } else if unsettled {
        painter.ctx().request_repaint_after(SETTLE);
    }
    painter.add(egui_wgpu::Callback::new_paint_callback(painter.clip_rect(), Draw { page: outlines.page, runs: draw, offset: at }));
}

/// The widest stretch, in screen points, that [`fewer_readings`] may open between two readings.
/// The curve drawn through the readings bows out beside a short stretch by up to about 2/27 of a
/// long one next to it, so this keeps the bow within a third of a screen point (issue #1232).
#[cfg(not(target_arch = "wasm32"))]
const SCREEN_GAP: f32 = 4.0;

/// A stroke with the readings dropped that cannot show at `zoom`: those within a third of a
/// screen point of the line through the rest, pressure counted as width, as long as dropping one
/// opens no stretch wider than [`SCREEN_GAP`]. At full size and larger the stroke is kept as it is.
#[cfg(not(target_arch = "wasm32"))]
fn fewer_readings(stroke: &Stroke, zoom: f32) -> std::borrow::Cow<'_, Stroke> {
    if zoom >= 1.0 || stroke.dabs.len() < 3 || stroke.tool == notecraft_ink::Tool::BrushPen {
        return std::borrow::Cow::Borrowed(stroke);
    }
    let tolerance = 0.33 / zoom.max(0.01);
    let gap = SCREEN_GAP / zoom.max(0.01);
    let half = stroke.width / 2.0;
    let points: Vec<[f32; 3]> = stroke.dabs.iter().map(|d| [d.x, d.y, d.pressure * half]).collect();
    let keep = notecraft_ink::thin::keep(&points, tolerance);
    let mut lean = stroke.clone();
    lean.dabs.clear();
    let mut following = stroke.dabs.iter().skip(1);
    for (dab, kept) in stroke.dabs.iter().zip(keep) {
        let next = following.next();
        if kept || lean.dabs.last().zip(next).is_some_and(|(last, next)| (next.x - last.x).hypot(next.y - last.y) > gap) {
            lean.dabs.push(*dab);
        }
    }
    std::borrow::Cow::Owned(lean)
}

/// A run of finished strokes as the graphics card has it ([`crate::inkgpu`]).
#[derive(Clone, Debug)]
struct RunOfStrokes {
    /// The strokes as they were when the run was built, to see when one changes.
    strokes: Vec<Stroke>,
    /// Where its ink can lie, zoomed, about the page's top left corner.
    reach: egui::Rect,
    /// Its triangles and the name the graphics card keeps them under, while it is near the screen.
    mesh: Option<(u64, std::sync::Arc<egui::epaint::Mesh>)>,
    /// The zoom the triangles were built at.
    zoom: f32,
}

impl Default for RunOfStrokes {
    fn default() -> Self {
        Self { strokes: Vec::new(), reach: egui::Rect::NOTHING, mesh: None, zoom: 1.0 }
    }
}

/// What is kept of one stroke between frames.
#[derive(Clone, Debug)]
struct Outline {
    /// The frame the stroke was last looked at in.
    frame: u64,
    /// The points `reach` and `shape` were made from.
    dabs: Vec<Dab>,
    /// Where its ink can lie, zoomed, about the page's top left corner.
    reach: egui::Rect,
    /// `None` until built, or after being let go; `Some(None)` for a stroke with nothing to draw.
    shape: Option<Option<egui::Shape>>,
}

impl Default for Outline {
    fn default() -> Self {
        Self { frame: 0, dabs: Vec::new(), reach: egui::Rect::NOTHING, shape: None }
    }
}

/// A box that holds all of a stroke's ink at `zoom`: the box of its readings, with room for the
/// nib at its widest, the curve bowing past a reading and the feathered edge.
fn reach_of(stroke: &Stroke, zoom: f32, feather: f32) -> egui::Rect {
    let mut reach = egui::Rect::NOTHING;
    for dab in &stroke.dabs {
        reach.extend_with(egui::pos2(dab.x * zoom, dab.y * zoom));
    }
    let spread = (reach.width().max(reach.height()) / 8.0).min(32.0 * zoom);
    reach.expand(stroke.width * stroke.gain.max(1.0) * zoom + spread + feather)
}

impl Outlines {
    /// Lets go of the shapes of strokes no longer painted (rubbed out, undone, or kept for
    /// another zoom), once there are many more kept than there are strokes.
    fn let_go(&mut self, frame: u64, strokes: usize) {
        if self.kept.len() > strokes * 2 + 64 {
            self.kept.retain(|_, outline| outline.frame == frame);
        }
    }
}

/// What a stroke's shape is kept under: the stroke itself, its points summed up, and how it is
/// shown. Two strokes can share a key; the points kept with the shape tell them apart.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct OutlineKey {
    tool: &'static str,
    colour: (u8, u8, u8),
    width: u32,
    gain: u32,
    fountain_flipped: bool,
    brush_trim: [u32; 2],
    line: LineType,
    zoom: u32,
    feather: u32,
    dark_page: bool,
    dabs: usize,
    first: (u32, u32, u32),
    last: (u32, u32, u32),
    /// Every point summed, so a stroke moved or reshaped between its ends is not taken for the
    /// one it was.
    sum: u64,
}

impl OutlineKey {
    fn of(stroke: &Stroke, zoom: f32, feather: f32, dark_page: bool) -> Self {
        let bits = |d: &Dab| (d.x.to_bits(), d.y.to_bits(), d.pressure.to_bits());
        let sum = stroke
            .dabs
            .iter()
            .fold(0u64, |sum, d| sum.rotate_left(5) ^ (u64::from(d.x.to_bits()) << 32 | u64::from(d.y.to_bits())) ^ u64::from(d.pressure.to_bits()));
        OutlineKey {
            tool: stroke.tool.id(),
            colour: (stroke.colour.0, stroke.colour.1, stroke.colour.2),
            width: stroke.width.to_bits(),
            gain: stroke.gain.to_bits(),
            fountain_flipped: stroke.fountain_flipped,
            brush_trim: stroke.brush_trim.map(f32::to_bits),
            line: stroke.line,
            zoom: zoom.to_bits(),
            feather: feather.to_bits(),
            dark_page,
            dabs: stroke.dabs.len(),
            first: stroke.dabs.first().map_or((0, 0, 0), bits),
            last: stroke.dabs.last().map_or((0, 0, 0), bits),
            sum,
        }
    }
}

#[cfg(test)]
thread_local! {
    static STROKE_SHAPES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many stroke shapes have been built on this thread, for tests.
#[cfg(test)]
fn stroke_shapes() -> usize {
    STROKE_SHAPES.with(std::cell::Cell::get)
}

/// A non-overlapping half disc, with the same physical-pixel fringe as the ribbon.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss, clippy::cast_sign_loss)]
fn round_cap(
    mesh: &mut egui::Mesh,
    centre: egui::Pos2,
    direction: egui::Vec2,
    fallback: egui::Vec2,
    radius: f32,
    feather: f32,
    colour: egui::Color32,
) {
    let length = direction.length();
    let outward = if length > f32::EPSILON { direction / length } else { fallback };
    let across = vec2(-outward.y, outward.x);
    let inner = (radius - feather / 2.0).max(0.0);
    let outer = radius + feather / 2.0;
    // Keep a broad or zoomed cap smooth, without making thin strokes needlessly dense.
    let segments = ((radius / feather).sqrt() * 3.0).ceil().clamp(6.0, 128.0) as u32;
    let base = mesh.vertices.len() as u32;
    mesh.colored_vertex(centre, colour);
    for i in 0..=segments {
        let normal = if i == 0 {
            -across
        } else if i == segments {
            across
        } else {
            let angle = std::f32::consts::PI * (i as f32 / segments as f32 - 0.5);
            outward * angle.cos() + across * angle.sin()
        };
        mesh.colored_vertex(centre + normal * inner, colour);
        mesh.colored_vertex(centre + normal * outer, egui::Color32::TRANSPARENT);
        if i > 0 {
            let a = base + 1 + (i - 1) * 2;
            let b = a + 2;
            mesh.add_triangle(base, a, b);
            mesh.add_triangle(a, a + 1, b);
            mesh.add_triangle(a + 1, b + 1, b);
        }
    }
}

/// The pointer's movements over `body` this frame, in page points, each with the force of the
/// touch reported just before it, or `pressure` until one is (a mouse reports none).
fn frame_moves(ui: &Ui, body: egui::Rect, origin: egui::Pos2, zoom: f32, pressure: f32) -> Vec<(f32, f32, f32)> {
    ui.input(|i| {
        let mut force = pressure;
        let mut moves = Vec::new();
        for event in &i.events {
            match event {
                egui::Event::Touch { force: Some(f), .. } if f.is_finite() => force = f.clamp(0.0, 1.0),
                egui::Event::PointerMoved(p) if body.contains(*p) => moves.push(((p.x - origin.x) / zoom, (p.y - origin.y) / zoom, force)),
                _ => {}
            }
        }
        moves
    })
}

/// Keeps a stroke drawn by hand. One past the stroke limit is kept where a copy and a warning follow
/// (`app/ink_recovery.rs`); elsewhere it is refused, or the page could be neither saved nor left.
fn keep_drawn(drawing: &mut Drawing, stroke: Stroke) -> bool {
    if cfg!(any(target_arch = "wasm32", target_os = "android")) { drawing.add(stroke) } else { drawing.add_past_limit(stroke) }
}

/// Writes a page's title, source and ink to a private archive in `folder` and returns where it is.
/// `replace` is an earlier archive of the same drawing this one takes the place of, once it is
/// whole. Without one, or when that one is gone or held by another program, it gets a name of its own.
/// `allowed` is asked last, before anything is replaced or appears under its name.
#[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
pub(crate) fn write_recovery_archive(
    drawing: &Drawing,
    folder: &Path,
    title: &str,
    body: &str,
    replace: Option<&Path>,
    allowed: impl FnOnce() -> std::io::Result<()>,
) -> std::io::Result<PathBuf> {
    use std::io::Write as _;
    std::fs::create_dir_all(folder)?;
    let mut pending = tempfile::NamedTempFile::new_in(folder)?;
    let mut archive = zip::ZipWriter::new(std::io::BufWriter::new(pending.as_file_mut()));
    let options = zip::write::SimpleFileOptions::default().large_file(true);
    archive.start_file("title.txt", options).map_err(std::io::Error::other)?;
    archive.write_all(title.as_bytes())?;
    archive.start_file("page-source.txt", options).map_err(std::io::Error::other)?;
    archive.write_all(body.as_bytes())?;
    archive.start_file("drawing.svg", options).map_err(std::io::Error::other)?;
    svg::write_recovery(drawing, &mut archive)?;
    archive.finish().map_err(std::io::Error::other)?.into_inner().map_err(|e| e.into_error())?.sync_all()?;
    allowed()?;
    if let Some(earlier) = replace.filter(|earlier| earlier.is_file()) {
        match pending.persist(earlier) {
            Ok(_) => return Ok(earlier.to_path_buf()),
            Err(e) => pending = e.file,
        }
    }
    // The time, process and count keep a name from being taken again after its archive is deleted.
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let stamp: String = notecraft_model::time::iso_now().chars().filter(char::is_ascii_alphanumeric).collect();
    let stem = format!("page-recovery-{stamp}-{}", std::process::id());
    for _ in 0..10_000 {
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let name = folder.join(format!("{stem}-{n}.zip"));
        match pending.persist_noclobber(&name) {
            Ok(_) => return Ok(name),
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => pending = e.file,
            Err(e) => return Err(e.error),
        }
    }
    Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "every ink recovery name is taken"))
}

/// One write of the ink, prepared on the window's thread and made anywhere ([`Pad::prepare_save`]).
pub struct InkWrite {
    pub file: PathBuf,
    /// What the file held when the drawing was read or last written: anything else there now
    /// was written by another window or program, and is not written over.
    expected: Option<Vec<u8>>,
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "linux")))]
    first_ink_retry: Option<FirstInkRetry>,
    /// The drawing to write, or `None` when nothing is drawn and the file goes.
    drawing: Option<Drawing>,
    /// The file holds more than the drawing does: it is kept beside it first (issue #157).
    keep_first: bool,
}

#[derive(Debug)]
struct InkTooLarge;

impl std::fmt::Display for InkTooLarge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("This drawing is too large to save. The existing ink file was not changed.")
    }
}

impl std::error::Error for InkTooLarge {}

/// The drawing as its file keeps it.
fn svg_text(drawing: &Drawing) -> std::io::Result<String> {
    #[cfg(test)]
    SVG_WRITES.with(|n| n.set(n.get() + 1));
    svg::write_editable(drawing).map_err(|_| std::io::Error::other(InkTooLarge))
}

#[cfg(test)]
thread_local! {
    static SVG_WRITES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many times a page's ink has been written out as SVG on this thread.
#[cfg(test)]
fn svg_writes() -> usize {
    SVG_WRITES.with(std::cell::Cell::get)
}

/// What a write left: the file as it now is, and where the original was kept if it was.
pub struct Written {
    bytes: Option<Vec<u8>>,
    kept: Option<PathBuf>,
}

impl Written {
    /// Whether the page has an ink file now.
    pub fn on_disk(&self) -> bool {
        self.bytes.is_some()
    }
}

/// Already encoded ink for a new page; it passed the same limit as an ordinary save.
pub struct InkCopy {
    text: Option<String>,
    keep_first: bool,
}

impl InkCopy {
    pub fn save_to(self, page: &Path) -> std::io::Result<()> {
        let file = page.join(FILE);
        let expected = match std::fs::read(&file) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        write_ink(&file, expected.as_deref(), self.keep_first, self.text)?;
        Ok(())
    }
}

impl InkWrite {
    /// Writes the ink, or takes the file away when nothing is drawn.
    pub fn run(self) -> std::io::Result<Written> {
        self.run_with(svg_text)
    }

    fn run_with(self, encode: impl FnOnce(&Drawing) -> std::io::Result<String>) -> std::io::Result<Written> {
        // Written out first, the slow part: the file is then checked for a change made by another
        // window as late as it can be, just before it is written.
        let text = self.drawing.as_ref().map(encode).transpose()?;
        write_ink_with(
            &self.file,
            self.expected.as_deref(),
            self.keep_first,
            text,
            None::<fn() -> std::io::Result<()>>,
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "linux")))]
            self.first_ink_retry.as_ref(),
        )
    }
}

fn write_ink(file: &Path, expected: Option<&[u8]>, keep_first: bool, text: Option<String>) -> std::io::Result<Written> {
    write_ink_with(
        file,
        expected,
        keep_first,
        text,
        None::<fn() -> std::io::Result<()>>,
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "linux")))]
        None,
    )
}

fn write_ink_with(
    file: &Path,
    expected: Option<&[u8]>,
    keep_first: bool,
    text: Option<String>,
    before_commit: Option<impl FnOnce() -> std::io::Result<()>>,
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "linux")))] first_ink_retry: Option<&FirstInkRetry>,
) -> std::io::Result<Written> {
    // Ink belongs to a page the store already created. A pending save may still
    // have the old path after the page was moved; never recreate the page folder
    // or report an erase as saved there. The ink worker does not move pages.
    let parent = file.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    if !std::fs::metadata(parent)?.is_dir() {
        return Err(std::io::Error::other("The ink destination is not in a page folder."));
    }
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "linux")))]
    let (text, first_ink_retry) = {
        let retry = first_ink_retry.filter(|_| expected.is_none());
        // If the strokes were erased while the initial write was interrupted,
        // finish with valid empty ink without unlinking a shared pathname.
        let text = if retry.is_some() && text.is_none() { Some(svg_text(&Drawing::default())?) } else { text };
        (text, retry)
    };
    let check_current = || {
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "linux")))]
        if let Some(retry) = first_ink_retry {
            retry.open_current(file)?;
            return Ok(false);
        }
        let current = match std::fs::read(file) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        if current.as_deref() != expected {
            return Err(std::io::Error::other("This drawing changed in another window or on disk. Keep your edits as a copy or reload."));
        }
        Ok(current.is_some())
    };
    let check_and_keep = || {
        if let Some(save_page) = before_commit {
            check_current()?;
            save_page()?;
        }
        if check_current()? && keep_first { keep_original(file).map(Some) } else { Ok(None) }
    };
    let kept = if let Some(text) = &text {
        #[cfg(target_os = "linux")]
        {
            // Compare with the loaded file after staging the new bytes, not before.
            replace_ink(file, |staged| std::io::Write::write_all(staged, text.as_bytes()), check_and_keep)?
        }
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "linux")))]
        {
            write_ink_in_place(file, expected, first_ink_retry, text.as_bytes(), check_and_keep)?
        }
        #[cfg(target_arch = "wasm32")]
        {
            // The browser filesystem replaces the entire file in memory in one operation.
            // Native file handles and sync_all are not available there.
            let kept = check_and_keep()?;
            std::fs::write(file, text.as_bytes())?;
            kept
        }
    } else {
        let kept = check_and_keep()?;
        match std::fs::remove_file(file) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        kept
    };
    Ok(Written { bytes: text.map(String::into_bytes), kept })
}

/// Stage beside the destination on the same filesystem. Only a complete staged file can replace ink.
#[cfg(target_os = "linux")]
fn replace_ink<T>(
    file: &Path,
    write: impl FnOnce(&mut std::fs::File) -> std::io::Result<()>,
    before_replace: impl FnOnce() -> std::io::Result<T>,
) -> std::io::Result<T> {
    use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
    let folder = file.parent().unwrap_or_else(|| Path::new("."));
    use notecraft_store::page::{INK_STAGING_HOME, INK_STAGING_PREFIX};
    let metadata = folder.join(INK_STAGING_HOME);
    match std::fs::create_dir(&metadata) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error),
    }
    if !std::fs::symlink_metadata(&metadata)?.is_dir() {
        return Err(std::io::Error::other("The ink staging location is not a regular directory."));
    }
    // The inner directory stays private even after the staged file receives the
    // published drawing's access ACL.
    let private = tempfile::Builder::new().prefix(INK_STAGING_PREFIX).permissions(std::fs::Permissions::from_mode(0o700)).tempdir_in(&metadata)?;
    let pending = private.path().join(FILE);
    let mut staged = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&pending)?;
    write(&mut staged)?;
    staged.sync_all()?;
    let original = open_linux_ink_destination(file)?;
    let stamp = original.as_ref().map(|(_, metadata)| *metadata);
    if let Some((original, _)) = original {
        // The page and its staging directory can have different inherited groups.
        // Match the published file before the related save, or refuse without changing it.
        set_staged_ink_group(&original, &staged)?;
    } else {
        // Although the payload stays in a private directory until publication, a first
        // drawing should have the same access settings as a new regular file on this page.
        set_new_ink_access(folder, &staged)?;
        staged.sync_all()?;
    }
    // The callback can save the page body. Check the same inode and access metadata again
    // after it finishes. The staging directory keeps the intermediate ACL private.
    let out = before_replace()?;
    let before = open_linux_ink_destination(file)?;
    if before.as_ref().map(|(_, metadata)| *metadata) != stamp {
        return Err(std::io::Error::other("The ink destination changed during the save."));
    }
    if let Some((original, observed)) = before {
        use std::os::unix::fs::MetadataExt as _;
        let expected = original.metadata()?;
        let candidate = staged.metadata()?;
        if (expected.uid(), expected.gid()) != (candidate.uid(), candidate.gid()) {
            return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "The replacement would change the ink file's owner or group."));
        }
        copy_ink_access_acl(&original, &staged)?;
        staged.set_permissions(original.metadata()?.permissions())?;
        staged.sync_all()?;
        drop(staged);
        if ink_file_stamp(&std::fs::symlink_metadata(file)?) != observed {
            return Err(std::io::Error::other("The ink destination changed during the save."));
        }
        // This is a late validation, not a lock against arbitrary non-cooperating writers.
        std::fs::rename(&pending, file)?;
    } else {
        drop(staged);
        use rustix::fs::{CWD, RenameFlags, renameat_with};
        publish_new_ink(&pending, file, || renameat_with(CWD, &pending, CWD, file, RenameFlags::NOREPLACE))?;
    }
    Ok(out)
}

/// Measure the page directory's actual file creation mode instead of changing the global umask.
#[cfg(target_os = "linux")]
fn set_new_ink_access(folder: &Path, staged: &std::fs::File) -> std::io::Result<()> {
    use rustix::fs::{Mode, OFlags, open};
    use rustix::io::Errno;
    let flags = OFlags::TMPFILE | OFlags::WRONLY | OFlags::EXCL | OFlags::CLOEXEC;
    match open(folder, flags, Mode::from_raw_mode(0o666)) {
        Ok(probe) => copy_new_ink_access(&std::fs::File::from(probe), staged),
        // Older kernels or some mounts do not support anonymous files. No drawing bytes
        // are ever written to this probe; remove its name before the save proceeds.
        Err(Errno::NOTSUP | Errno::NOSYS | Errno::INVAL | Errno::ISDIR | Errno::NOENT) => {
            let probe = tempfile::Builder::new()
                .prefix(".ink-access-")
                .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o666))
                .tempfile_in(folder)?;
            let result = copy_new_ink_access(probe.as_file(), staged);
            probe.close()?;
            result
        }
        Err(error) => Err(error.into()),
    }
}

#[cfg(target_os = "linux")]
fn copy_new_ink_access(probe: &std::fs::File, staged: &std::fs::File) -> std::io::Result<()> {
    set_staged_ink_group(probe, staged)?;
    copy_ink_access_acl(probe, staged)?;
    staged.set_permissions(probe.metadata()?.permissions())
}

#[cfg(target_os = "linux")]
fn set_staged_ink_group(original: &std::fs::File, staged: &std::fs::File) -> std::io::Result<()> {
    use rustix::fs::{Gid, fchown};
    use std::os::unix::fs::MetadataExt as _;
    let expected = original.metadata()?;
    let current = staged.metadata()?;
    if let Some(group) = ink_group_to_match((expected.uid(), expected.gid()), (current.uid(), current.gid()))? {
        // Change only the group on the private file, not the owner or the published drawing.
        fchown(staged, None, Some(Gid::from_raw(group)))?;
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn ink_group_to_match(original: (u32, u32), staged: (u32, u32)) -> std::io::Result<Option<u32>> {
    if original.0 != staged.0 {
        return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "The staged ink file would have the wrong owner."));
    }
    Ok((original.1 != staged.1).then_some(original.1))
}

#[cfg(target_os = "linux")]
fn publish_new_ink(pending: &Path, file: &Path, rename: impl FnOnce() -> rustix::io::Result<()>) -> std::io::Result<()> {
    use rustix::io::Errno;
    match rename() {
        Ok(()) => Ok(()),
        // Both operations refuse to replace an existing name. The temporary directory
        // cleans up the extra link after successful publication.
        Err(Errno::NOTSUP | Errno::NOSYS | Errno::INVAL) => std::fs::hard_link(pending, file),
        Err(error) => Err(error.into()),
    }
}

#[cfg(target_os = "linux")]
type InkFileStamp = (u64, u64, i64, i64);

#[cfg(target_os = "linux")]
fn ink_file_stamp(meta: &std::fs::Metadata) -> InkFileStamp {
    use std::os::unix::fs::MetadataExt as _;
    (meta.dev(), meta.ino(), meta.ctime(), meta.ctime_nsec())
}

#[cfg(target_os = "linux")]
fn open_linux_ink_destination(file: &Path) -> std::io::Result<Option<(std::fs::File, InkFileStamp)>> {
    let listed = match std::fs::symlink_metadata(file) {
        Ok(meta) if meta.is_file() => meta,
        Ok(_) => return Err(std::io::Error::other("The ink destination is not a regular file.")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    // Rename permission may not sidestep restrictions on writing an existing drawing.
    let original = std::fs::OpenOptions::new().write(true).open(file)?;
    let opened = original.metadata()?;
    if ink_file_stamp(&listed) != ink_file_stamp(&opened) {
        return Err(std::io::Error::other("The ink destination changed during the save."));
    }
    Ok(Some((original, ink_file_stamp(&opened))))
}

/// Platforms without a permission-preserving rename retain the old inode. The drawing has
/// already passed the editable reader limits; an I/O failure attempts to put the old bytes back.
#[cfg(all(not(target_arch = "wasm32"), any(test, not(target_os = "linux"))))]
fn write_ink_in_place<T>(
    path: &Path,
    expected: Option<&[u8]>,
    retry: Option<&FirstInkRetry>,
    new: &[u8],
    before_write: impl FnOnce() -> std::io::Result<T>,
) -> std::io::Result<T> {
    use std::io::{Read as _, Seek as _, Write as _};

    let existing = match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => {
            let opened = std::fs::OpenOptions::new().read(true).write(true).open(path)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt as _;
                let actual = opened.metadata()?;
                if (meta.dev(), meta.ino()) != (actual.dev(), actual.ino()) {
                    return Err(std::io::Error::other("The ink destination changed during the save."));
                }
            }
            Some(opened)
        }
        Ok(_) => return Err(std::io::Error::other("The ink destination is not a regular file.")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let out = before_write()?;
    let fail_changed = || std::io::Error::other("This drawing changed in another window or on disk. Keep your edits as a copy or reload.");
    let file = if let Some(old) = expected {
        let mut file = existing.ok_or_else(fail_changed)?;
        check_ink_handle(path, &file)?;
        let mut current = Vec::new();
        (&mut file).take(old.len() as u64 + 1).read_to_end(&mut current)?;
        if current != old {
            return Err(fail_changed());
        }
        check_ink_handle(path, &file)?;
        let write = |file: &mut std::fs::File, bytes: &[u8]| -> std::io::Result<()> {
            file.rewind()?;
            file.write_all(bytes)?;
            file.set_len(bytes.len() as u64)?;
            file.sync_all()
        };
        if let Err(error) = write(&mut file, new) {
            if let Err(restore) = write(&mut file, old) {
                return Err(std::io::Error::other(format!("{error}; could not restore the previous ink: {restore}")));
            }
            return Err(error);
        }
        file
    } else {
        write_first_ink(path, retry, new, |file, bytes| file.write(bytes), std::fs::File::sync_all)?
    };
    // If an outside writer replaced the path while we wrote, leave the live drawing
    // dirty so the window never reports that the detached write reached the page.
    check_ink_handle(path, &file)?;
    Ok(out)
}

#[cfg(all(not(target_arch = "wasm32"), any(test, not(target_os = "linux"))))]
#[derive(Clone)]
struct FirstInkRetry {
    // Keep the original file identity alive; do not take ownership of a replacement.
    file: std::sync::Arc<std::fs::File>,
    bytes: std::sync::Arc<[u8]>,
}

#[cfg(all(not(target_arch = "wasm32"), any(test, not(target_os = "linux"))))]
impl std::fmt::Debug for FirstInkRetry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FirstInkRetry").field("bytes_len", &self.bytes.len()).finish_non_exhaustive()
    }
}

#[cfg(all(not(target_arch = "wasm32"), any(test, not(target_os = "linux"))))]
impl FirstInkRetry {
    fn open_current(&self, path: &Path) -> std::io::Result<Option<std::fs::File>> {
        use std::io::Read as _;
        if let Err(error) = check_ink_handle(path, &self.file) {
            return if error.kind() == std::io::ErrorKind::NotFound { Ok(None) } else { Err(error) };
        }
        let mut file = std::fs::OpenOptions::new().read(true).write(true).open(path)?;
        if !same_ink_handle(&file, &self.file)? {
            return Err(std::io::Error::other("The ink destination changed during the save."));
        }
        let mut bytes = Vec::new();
        (&mut file).take(self.bytes.len() as u64 + 1).read_to_end(&mut bytes)?;
        if bytes.as_slice() != self.bytes.as_ref() {
            return Err(std::io::Error::other("This drawing changed in another window or on disk. Keep your edits as a copy or reload."));
        }
        check_ink_handle(path, &file)?;
        Ok(Some(file))
    }
}

#[cfg(all(not(target_arch = "wasm32"), any(test, not(target_os = "linux"))))]
#[derive(Debug)]
struct InterruptedFirstInk {
    error: std::io::Error,
    retry: FirstInkRetry,
}

#[cfg(all(not(target_arch = "wasm32"), any(test, not(target_os = "linux"))))]
impl std::fmt::Display for InterruptedFirstInk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.error, f)
    }
}

#[cfg(all(not(target_arch = "wasm32"), any(test, not(target_os = "linux"))))]
impl std::error::Error for InterruptedFirstInk {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.error)
    }
}

#[cfg(all(not(target_arch = "wasm32"), any(test, not(target_os = "linux"))))]
fn write_first_ink(
    path: &Path,
    retry: Option<&FirstInkRetry>,
    new: &[u8],
    mut write: impl FnMut(&mut std::fs::File, &[u8]) -> std::io::Result<usize>,
    finish: impl FnOnce(&std::fs::File) -> std::io::Result<()>,
) -> std::io::Result<std::fs::File> {
    use std::io::Seek as _;
    let previous = retry.map(|retry| retry.open_current(path).map(|f| f.map(|file| (file, retry.bytes.as_ref())))).transpose()?.flatten();
    let (mut file, old) = match previous {
        Some(previous) => previous,
        None => (std::fs::OpenOptions::new().write(true).create_new(true).open(path)?, &[][..]),
    };
    let mut count = 0;
    let mut truncated = false;
    let result = (|| {
        file.rewind()?;
        while count < new.len() {
            match write(&mut file, &new[count..]) {
                Ok(0) => return Err(std::io::Error::from(std::io::ErrorKind::WriteZero)),
                Ok(n) => count += n,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
        file.set_len(new.len() as u64)?;
        truncated = true;
        finish(&file)
    })();
    if let Err(error) = result {
        // Only remember bytes this save knows it wrote. Never read another writer's
        // edits back and mistake them for the interrupted local write on the next try.
        let mut bytes = new[..count].to_vec();
        if !truncated && count < old.len() {
            bytes.extend_from_slice(&old[count..]);
        }
        let retry = FirstInkRetry { file: std::sync::Arc::new(file), bytes: bytes.into() };
        return Err(std::io::Error::new(error.kind(), InterruptedFirstInk { error, retry }));
    }
    Ok(file)
}

#[cfg(all(not(target_arch = "wasm32"), any(test, not(target_os = "linux"))))]
fn same_ink_handle(first: &std::fs::File, second: &std::fs::File) -> std::io::Result<bool> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        let a = first.metadata()?;
        let b = second.metadata()?;
        Ok((a.dev(), a.ino()) == (b.dev(), b.ino()))
    }
    #[cfg(windows)]
    {
        use same_file::Handle;
        Ok(Handle::from_file(first.try_clone()?)? == Handle::from_file(second.try_clone()?)?)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (first, second);
        Ok(false)
    }
}

#[cfg(all(not(target_arch = "wasm32"), any(test, not(target_os = "linux"))))]
fn check_ink_handle(path: &Path, opened: &std::fs::File) -> std::io::Result<()> {
    let current = std::fs::symlink_metadata(path)?;
    if !current.is_file() {
        return Err(std::io::Error::other("The ink destination is not a regular file."));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        let actual = opened.metadata()?;
        if (current.dev(), current.ino()) == (actual.dev(), actual.ino()) {
            return Ok(());
        }
    }
    #[cfg(windows)]
    {
        use same_file::Handle;
        if Handle::from_path(path)? == Handle::from_file(opened.try_clone()?)? {
            return Ok(());
        }
    }
    Err(std::io::Error::other("The ink destination changed during the save."))
}

/// A rename does not carry Linux POSIX access ACLs, and a new inode can inherit a
/// different ACL from its parent directory. Copy the old ACL (or clear any inherited one).
/// Unexpected read or write errors prevent the rename instead of dropping restrictions.
#[cfg(target_os = "linux")]
fn copy_ink_access_acl(original: &std::fs::File, staged: &std::fs::File) -> std::io::Result<()> {
    use rustix::fs::{XattrFlags, fgetxattr, fremovexattr, fsetxattr};
    use rustix::io::Errno;
    const ACCESS: &str = "system.posix_acl_access";
    let mut acl = vec![0; 64 * 1024];
    match fgetxattr(original, ACCESS, acl.as_mut_slice()) {
        Ok(size) => Ok(fsetxattr(staged, ACCESS, &acl[..size], XattrFlags::empty())?),
        Err(Errno::NODATA | Errno::NOTSUP) => match fremovexattr(staged, ACCESS) {
            Ok(()) | Err(Errno::NODATA | Errno::NOTSUP) => Ok(()),
            Err(e) => Err(e.into()),
        },
        Err(e) => Err(e.into()),
    }
}

/// Copies the ink file `file` as it is to `ink.svg.bak`, or the first free `ink-N.svg.bak`,
/// beside it. Not an `.svg`, so nothing takes the copy for the page's ink or for a picture of it.
fn keep_original(file: &Path) -> std::io::Result<PathBuf> {
    let folder = file.parent().map(Path::to_path_buf).unwrap_or_default();

    for n in 1usize..=10_000 {
        let name = if n == 1 { format!("{FILE}.bak") } else { format!("ink-{n}.svg.bak") };
        let kept = folder.join(name);
        #[cfg(target_arch = "wasm32")]
        match std::fs::metadata(&kept) {
            Ok(_) => continue,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // The browser tree is single-threaded; no other writer can claim the name
                // between this check and the whole-file copy.
                std::fs::copy(file, &kept)?;
                return Ok(kept);
            }
            Err(e) => return Err(e),
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt as _;
                options.mode(0o600);
            }
            match options.open(&kept) {
                Ok(mut out) => {
                    let copied = std::fs::File::open(file).and_then(|mut original| std::io::copy(&mut original, &mut out));
                    drop(out);
                    if let Err(e) = copied {
                        let _ = std::fs::remove_file(&kept);
                        return Err(e);
                    }
                    return Ok(kept);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
    }
    Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "every name for keeping the original ink file is taken"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_store::testing::TempDir;

    fn stroke(x: f32) -> Stroke {
        let mut s = Stroke::new(Tool::Pen, Rgb(0xd0, 0x21, 0x21), 4.0);
        s.dabs.push(Dab::new(x, 40.0, 0.3));
        s.dabs.push(Dab::new(x + 30.0, 40.0, 1.0));
        s
    }

    /// Issue #1232: zoomed out, a box had lines sticking out past its corners and bulging sides.
    /// The straight runs were thinned away, and the curve bowed between the readings left.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_box_zoomed_out_keeps_straight_sides() {
        use notecraft_ink::shapes::{self, Shape};
        // A square, and a rounded box as wide as the one in the report.
        for (kind, width) in [(Shape::Square, 200.0), (Shape::RoundedRectangle, 1000.0)] {
            // Fed to the stroke as the shape tool does it.
            let mut drawn = Stroke::new(Tool::Pen, Rgb::BLACK, 2.0);
            for dab in shapes::trace(kind, (0.0, 0.0), (width, 200.0), 0.6) {
                drawn.add(dab);
            }
            for d in shape::centre_every(&fewer_readings(&drawn, 0.5), 1.0) {
                assert!(d.x > -1.0 && d.x < width + 1.0 && d.y > -1.0 && d.y < 201.0, "{kind:?} sticks out at {},{}", d.x, d.y);
                // The sides are straight: away from the corners every point is on one of them.
                let corner = d.x.min(width - d.x) < 45.0 && d.y.min(200.0 - d.y) < 45.0;
                let off = d.x.abs().min((width - d.x).abs()).min(d.y.abs()).min((200.0 - d.y).abs());
                assert!(corner || off < 1.0, "{kind:?} bows at {},{}", d.x, d.y);
            }
        }
    }

    #[test]
    fn undo_after_a_migration_never_discards_the_imported_strokes() {
        let t = TempDir::new("ink-baseline");
        let mut pad = Pad::of_page(t.path());
        assert!(pad.drawing.add(stroke(10.0)));
        pad.save().expect("migrated ink");
        pad = pad.with_kept();
        assert!(pad.drawing.add(stroke(90.0)));
        pad.touched = true;
        assert!(pad.settle());
        assert!(pad.undo());
        assert_eq!(pad.drawing.strokes, [stroke(10.0)]);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn permission_preserving_ink_save_keeps_the_original_file_identity() {
        let folder = TempDir::new("ink-identity");
        let file = folder.path().join(FILE);
        let link = folder.path().join("linked.svg");
        std::fs::write(&file, "original drawing").expect("original");
        std::fs::hard_link(&file, &link).expect("second name for the same file");
        write_ink_in_place(&file, Some(b"original drawing"), None, b"new ink", || Ok(())).expect("update original");
        assert_eq!(std::fs::read(&link).expect("same file"), b"new ink");
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn first_in_place_ink_save_creates_the_file_without_clobbering() {
        let folder = TempDir::new("ink-first-save");
        let file = folder.path().join(FILE);
        write_ink_in_place(&file, None, None, b"first drawing", || Ok(())).expect("create drawing");
        let error = write_ink_in_place(&file, None, None, b"another drawing", || Ok(())).expect_err("refuse to overwrite");
        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&file).expect("original"), b"first drawing");
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_first_ink_write_does_not_remove_a_replacement() {
        let folder = TempDir::new("ink-first-save-interrupted");
        let file = folder.path().join(FILE);
        let moved = folder.path().join("interrupted.svg");
        let error = write_first_ink(&file, None, b"partial", std::io::Write::write, |_| {
            std::fs::rename(&file, &moved)?;
            std::fs::write(&file, b"other writer's drawing")?;
            Err(std::io::Error::other("injected write failure"))
        })
        .expect_err("save must fail");
        assert_eq!(error.to_string(), "injected write failure");
        assert_eq!(std::fs::read(&file).expect("replacement survives"), b"other writer's drawing");
        assert_eq!(std::fs::read(&moved).expect("detached file"), b"partial");
        let retry = &error.get_ref().unwrap().downcast_ref::<InterruptedFirstInk>().unwrap().retry;
        assert!(write_ink_in_place(&file, None, Some(retry), b"must not replace", || Ok(())).is_err());
        assert_eq!(std::fs::read(&file).expect("replacement survives retry"), b"other writer's drawing");
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn interrupted_first_write_retries_only_its_own_unchanged_bytes() {
        let folder = TempDir::new("ink-first-save-retry");
        let file = folder.path().join(FILE);
        let mut first = true;
        let error = write_first_ink(
            &file,
            None,
            b"first longer drawing",
            |f, b| {
                if std::mem::take(&mut first) { std::io::Write::write(f, &b[..5]) } else { Err(std::io::Error::other("partial write")) }
            },
            |_| panic!("partial write must not be synced"),
        )
        .expect_err("first save failed");
        assert_eq!(std::fs::read(&file).expect("partial ink"), b"first");
        let retry = &error.get_ref().unwrap().downcast_ref::<InterruptedFirstInk>().unwrap().retry;
        write_ink_in_place(&file, None, Some(retry), b"including corrections", || Ok(())).expect("retry owned drawing");
        assert_eq!(std::fs::read(&file).expect("saved ink"), b"including corrections");
        assert!(write_ink_in_place(&file, None, Some(retry), b"stale retry", || Ok(())).is_err());
        assert_eq!(std::fs::read(&file).expect("newer ink unaffected"), b"including corrections");
        std::fs::remove_file(&file).expect("another process removed the file");
        write_ink_in_place(&file, None, Some(retry), b"fresh drawing", || Ok(())).expect("retry into a now vacant destination");
        assert_eq!(std::fs::read(&file).expect("fresh drawing saved"), b"fresh drawing");
    }

    #[cfg(all(any(unix, windows), not(target_os = "linux")))]
    #[test]
    fn pad_retries_an_interrupted_first_save_and_keeps_live_edits() {
        let folder = TempDir::new("pad-first-save-retry");
        let mut pad = Pad::of_page(folder.path());
        assert!(pad.drawing.add(stroke(10.0)));
        pad.dirty = true;
        let pending =
            write_first_ink(&pad.file, None, b"uncommitted bytes", std::io::Write::write, |_| Err(std::io::Error::other("injected sync failure")))
                .expect_err("write interrupted");
        assert!(pad.apply_save(Err(pending), true).is_err());
        assert!(pad.dirty && !pad.on_disk() && pad.matches_disk());

        // A failed staged conversion updates the on-disk retry fingerprint, not the live strokes.
        let mut staged = pad.clone();
        staged.drawing = Drawing::default();
        let again = write_first_ink(&staged.file, staged.first_ink_retry.as_ref(), b"staged conversion bytes", std::io::Write::write, |_| {
            Err(std::io::Error::other("injected staged sync failure"))
        })
        .expect_err("staged write interrupted");
        let again = staged.apply_save(Err(again), true).expect_err("staging failed");
        assert!(!pad.matches_disk() && staged.matches_disk());
        pad.remember_interrupted_first_save(&again);
        assert!(pad.matches_disk() && pad.dirty && !pad.on_disk());
        assert_eq!(pad.drawing.strokes, [stroke(10.0)]);
        assert!(pad.drawing.add(stroke(80.0)));
        let saved = pad.prepare_save().run();
        pad.apply_save(saved, true).expect("retry first save");
        assert!(pad.on_disk() && pad.matches_disk() && !pad.dirty);
        assert_eq!(Pad::of_page(folder.path()).strokes(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn in_place_ink_save_rejects_a_replaced_path_with_unchanged_bytes() {
        let folder = TempDir::new("ink-detached-handle");
        let file = folder.path().join(FILE);
        let moved = folder.path().join("moved.svg");
        std::fs::write(&file, b"same ink").expect("original");
        let saved = write_ink_in_place(&file, Some(b"same ink"), None, b"edited", || {
            std::fs::rename(&file, &moved)?;
            std::fs::write(&file, b"same ink")
        });
        assert!(saved.is_err(), "the pathname no longer refers to the opened file");
        assert_eq!(std::fs::read(&file).expect("replacement"), b"same ink");
        assert_eq!(std::fs::read(&moved).expect("original"), b"same ink");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn hard_link_fallback_publishes_a_new_drawing_without_overwriting_one() {
        let folder = TempDir::new("ink-non-clobber-fallback");
        let staged = folder.path().join("staged");
        let file = folder.path().join(FILE);
        std::fs::write(&staged, b"staged ink").expect("stage");
        publish_new_ink(&staged, &file, || Err(rustix::io::Errno::NOTSUP)).expect("publish with fallback");
        std::fs::remove_file(&staged).expect("clean up staged name");
        std::fs::write(&staged, b"another drawing").expect("stage something different");
        let error = publish_new_ink(&staged, &file, || Err(rustix::io::Errno::NOTSUP)).expect_err("refuse an existing name");
        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&file).expect("first drawing"), b"staged ink");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn ink_replacement_refuses_a_permission_change_during_a_related_save() {
        use std::os::unix::fs::PermissionsExt as _;
        let folder = TempDir::new("ink-permission-change");
        let file = folder.path().join(FILE);
        std::fs::write(&file, "original").expect("original");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).expect("initial mode");
        let saved = replace_ink(
            &file,
            |staged| std::io::Write::write_all(staged, b"new ink"),
            || std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)),
        );
        assert!(saved.is_err(), "do not publish earlier permissions");
        assert_eq!(std::fs::metadata(&file).expect("current mode").permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::read(&file).expect("original"), b"original");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn replacing_ink_keeps_the_linux_access_acl() {
        use rustix::fs::{XattrFlags, fgetxattr, fsetxattr};
        use rustix::io::Errno;

        let folder = tempfile::tempdir().expect("ink folder");
        let file = folder.path().join(FILE);
        std::fs::write(&file, "original").expect("original ink");
        let original = std::fs::File::open(&file).expect("open original");
        let key = "system.posix_acl_access";
        // Linux's fixture encoding: version, then sorted (tag, mode, id) entries.
        let mut acl = 2u32.to_le_bytes().to_vec();
        for (tag, mode, id) in
            [(1u16, 6u16, u32::MAX), (2, 4, rustix::process::getuid().as_raw()), (4, 0, u32::MAX), (16, 4, u32::MAX), (32, 0, u32::MAX)]
        {
            acl.extend(tag.to_le_bytes());
            acl.extend(mode.to_le_bytes());
            acl.extend(id.to_le_bytes());
        }
        match fsetxattr(&original, key, &acl, XattrFlags::empty()) {
            Ok(()) => {}
            Err(Errno::NOTSUP) => return,
            Err(e) => panic!("set fixture ACL: {e}"),
        }
        replace_ink(&file, |staged| std::io::Write::write_all(staged, b"new ink"), || Ok(())).expect("save with ACL");
        let saved = std::fs::File::open(&file).expect("open replacement");
        let mut found = [0; 128];
        let size = fgetxattr(&saved, key, &mut found[..]).expect("read preserved ACL");
        assert_eq!(&found[..size], acl);
        assert_eq!(std::fs::read(file).expect("replacement contents"), b"new ink");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn first_ink_has_the_access_settings_of_an_ordinary_new_file() {
        use rustix::fs::{XattrFlags, fgetxattr, fsetxattr};
        use rustix::io::Errno;
        use std::os::unix::fs::MetadataExt as _;

        let t = tempfile::tempdir().expect("page directory");
        let path = t.path();
        let directory = std::fs::File::open(path).expect("open page directory");
        let access = "system.posix_acl_access";
        let mut acl = 2u32.to_le_bytes().to_vec();
        for (tag, mode, id) in
            [(1u16, 7u16, u32::MAX), (2, 5, rustix::process::getuid().as_raw()), (4, 4, u32::MAX), (16, 5, u32::MAX), (32, 0, u32::MAX)]
        {
            acl.extend(tag.to_le_bytes());
            acl.extend(mode.to_le_bytes());
            acl.extend(id.to_le_bytes());
        }
        let has_acl = match fsetxattr(&directory, "system.posix_acl_default", &acl, XattrFlags::empty()) {
            Ok(()) => true,
            Err(Errno::NOTSUP) => false,
            Err(e) => panic!("set default ACL: {e}"),
        };
        let ordinary = std::fs::File::create_new(path.join("ordinary")).expect("create regular page file");
        let original = ordinary.metadata().expect("regular page file metadata");
        let target = path.join(FILE);
        replace_ink(&target, |staged| std::io::Write::write_all(staged, b"first ink"), || Ok(())).expect("publish first drawing");
        let published = std::fs::File::open(&target).expect("open drawing");
        let actual = published.metadata().expect("drawing metadata");
        assert_eq!((actual.uid(), actual.gid(), actual.mode() & 0o777), (original.uid(), original.gid(), original.mode() & 0o777));
        if has_acl {
            let (mut expected, mut found) = ([0; 128], [0; 128]);
            let expected_size = fgetxattr(&ordinary, access, &mut expected[..]).expect("inherited ACL");
            let found_size = fgetxattr(&published, access, &mut found[..]).expect("published ACL");
            assert_eq!(&found[..found_size], &expected[..expected_size]);
        }
        assert_eq!(std::fs::read(target).expect("published data"), b"first ink");
        assert!(
            std::fs::read_dir(path).expect("read page").all(|entry| !entry
                .expect("page entry")
                .file_name()
                .to_string_lossy()
                .starts_with(".ink-access-")),
            "no probe stays behind"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn ink_group_selection_keeps_the_owner_and_matches_the_original_group() {
        assert_eq!(ink_group_to_match((50, 20), (50, 10)).expect("same owner"), Some(20));
        assert_eq!(ink_group_to_match((50, 10), (50, 10)).expect("same owner and group"), None);
        assert_eq!(ink_group_to_match((50, 20), (60, 10)).expect_err("different owner").kind(), std::io::ErrorKind::PermissionDenied);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn subsequent_ink_saves_keep_the_group_inherited_on_first_publication() {
        use rustix::fs::fchown;
        use rustix::process::{getegid, getgroups};
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};

        let primary = getegid();
        let Some(other) = getgroups().expect("supplementary groups").into_iter().find(|group| *group != primary) else {
            // A single-group test account cannot set up the differing setgid directories.
            return;
        };
        let t = tempfile::tempdir().expect("page directory");
        let folder = t.path();
        let metadata = folder.join(notecraft_store::page::INK_STAGING_HOME);
        std::fs::create_dir(&metadata).expect("existing staging root");
        let page_dir = std::fs::File::open(folder).expect("open page folder");
        let stage_dir = std::fs::File::open(&metadata).expect("open staging root");
        fchown(&stage_dir, None, Some(primary)).expect("staging root group");
        fchown(&page_dir, None, Some(other)).expect("new page group");
        stage_dir.set_permissions(std::fs::Permissions::from_mode(0o2700)).expect("staging root setgid");
        page_dir.set_permissions(std::fs::Permissions::from_mode(0o2700)).expect("page folder setgid");
        let file = folder.join(FILE);
        let save = |bytes: &[u8]| {
            replace_ink(
                &file,
                |staged| {
                    assert_eq!(staged.metadata()?.gid(), primary.as_raw());
                    std::io::Write::write_all(staged, bytes)
                },
                || Ok(()),
            )
        };
        save(b"first drawing").expect("first ink publication");
        let first = std::fs::metadata(&file).expect("published drawing");
        assert_eq!(first.gid(), other.as_raw());
        save(b"second drawing").expect("replace ink with the published group");
        let second = std::fs::metadata(&file).expect("replacement drawing");
        assert_eq!((second.uid(), second.gid(), second.mode()), (first.uid(), first.gid(), first.mode()));
        assert_eq!(std::fs::read(file).expect("replacement contents"), b"second drawing");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn staged_ink_is_private_and_preserves_the_existing_mode() {
        use std::os::unix::fs::PermissionsExt as _;
        let t = TempDir::new("ink-permissions");
        let file = t.path().join(FILE);
        std::fs::write(&file, "private original").expect("original");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).expect("restricted original");
        let bytes = b"replacement ink";
        replace_ink(
            &file,
            |staged| {
                let private = std::fs::read_dir(t.path().join(notecraft_store::page::INK_STAGING_HOME))?
                    .filter_map(Result::ok)
                    .find(|entry| entry.path().is_dir())
                    .expect("private staging directory");
                assert_eq!(private.metadata()?.permissions().mode() & 0o077, 0, "other users cannot enter the staging directory");
                std::io::Write::write_all(staged, bytes)
            },
            || Ok(()),
        )
        .expect("replace ink");
        assert_eq!(std::fs::metadata(&file).expect("permissions").permissions().mode() & 0o777, 0o640);
        assert_eq!(std::fs::read(file).expect("replacement"), bytes);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_ink_staging_refuses_a_metadata_symlink() {
        let t = TempDir::new("ink-staging-root");
        let outside = TempDir::new("ink-staging-outside");
        let file = t.path().join(FILE);
        std::fs::write(&file, b"saved").expect("saved ink");
        std::os::unix::fs::symlink(outside.path(), t.path().join(notecraft_store::page::INK_STAGING_HOME)).expect("symlink");
        let error =
            replace_ink(&file, |_| -> std::io::Result<()> { panic!("do not write into a linked directory") }, || Ok(())).expect_err("reject link");
        assert!(error.to_string().contains("not a regular directory"));
        assert_eq!(std::fs::read(file).expect("ink unchanged"), b"saved");
        assert_eq!(std::fs::read_dir(outside.path()).expect("outside").count(), 0);
    }

    #[test]
    fn erasing_migrated_ink_retains_its_receipt_when_the_body_is_stale() {
        let t = TempDir::new("ink-empty-receipt");
        let old_path = "assets/drawing-1.svg";
        std::fs::create_dir(t.path().join("assets")).expect("assets");
        let mut drawing = Drawing::new(SHEET_W, SHEET_H);
        assert!(drawing.add(stroke(10.0)));
        std::fs::write(t.path().join(old_path), svg::write_editable(&drawing).expect("legacy ink")).expect("source");
        let mut pad = Pad::of_page(t.path());
        assert_eq!(pad.absorb(t.path(), old_path), Some(1));
        pad.save().expect("write migrated ink");
        pad.drawing.strokes.clear();
        pad.dirty = true;
        pad.save().expect("write erasure and keep receipts");
        let mut reopened = Pad::of_page(t.path());
        assert_eq!(reopened.absorb(t.path(), old_path), Some(0));
        assert_eq!(reopened.strokes(), 0);
        assert!(!reopened.dirty);
    }

    #[test]
    fn stale_ink_prevents_saving_the_related_page_body() {
        let t = TempDir::new("stale-conversion-ink");
        let file = t.path().join(FILE);
        std::fs::write(&file, "a newer drawing").expect("drawing on disk");
        for replacement in [None, Some("converted ink".to_owned())] {
            let saved = write_ink_with(
                &file,
                Some(b"an older drawing"),
                false,
                replacement,
                Some(|| -> std::io::Result<()> { panic!("a stale drawing must not let the conversion save the page") }),
                #[cfg(all(not(target_arch = "wasm32"), not(target_os = "linux")))]
                None,
            );
            assert!(saved.is_err());
            assert_eq!(std::fs::read_to_string(&file).expect("drawing remains"), "a newer drawing");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn partial_temporary_ink_write_cannot_truncate_the_live_drawing() {
        use std::io::Write as _;
        let t = TempDir::new("partial-ink-write");
        let file = t.path().join(FILE);
        std::fs::write(&file, b"old ink is still here").expect("old ink");
        let error = replace_ink(
            &file,
            |staged| {
                staged.write_all(b"partially written new ink")?;
                Err(std::io::Error::other("simulated write failure"))
            },
            || -> std::io::Result<()> { panic!("a failed staged write must not attempt replacement") },
        );
        assert!(error.is_err());
        assert_eq!(std::fs::read(&file).expect("ink stays"), b"old ink is still here");
        assert_eq!(std::fs::read_dir(t.path().join(notecraft_store::page::INK_STAGING_HOME)).expect("metadata").count(), 0);
    }

    #[test]
    fn scaled_replay_and_preview_keep_fine_dots_in_page_units() {
        let mut stroke = Stroke::new(Tool::Pen, Rgb::BLACK, 0.4);
        stroke.line = LineType::Dotted;
        stroke.dabs = vec![Dab::new(0.0, 0.0, 1.0), Dab::new(40.0, 0.0, 1.0)];
        for (zoom, dark_page) in [(0.2, false), (0.5, false), (2.0, true)] {
            let ctx = egui::Context::default();
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(120.0, 120.0));
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| paint_page_stroke(ui.painter(), egui::pos2(10.0, 20.0), &stroke, zoom, dark_page));
            out.textures_delta.clear();
            let piece_counts: Vec<_> = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Vec(pieces) => Some(pieces.len()),
                    _ => None,
                })
                .collect();
            for shape in &out.shapes {
                if let egui::Shape::Vec(pieces) = &shape.shape {
                    for piece in pieces {
                        let egui::Shape::Circle(circle) = piece else { panic!("dotted line must have round dots") };
                        assert!((circle.radius - 0.2 * zoom).abs() < 0.001);
                    }
                }
            }
            assert_eq!(piece_counts, [27], "fine dots still fall every 1.5 page points at zoom {zoom}");
        }
    }

    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    fn recovered_file(path: &Path, name: &str) -> String {
        use std::io::Read as _;
        let mut archive = zip::ZipArchive::new(std::fs::File::open(path).expect("recovery archive")).expect("read archive");
        let mut entry = archive.by_name(name).expect("recovery part");
        let mut text = String::new();
        entry.read_to_string(&mut text).expect("read recovery part");
        text
    }

    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    #[test]
    fn recovery_export_never_replaces_the_live_file_or_an_earlier_picture() {
        let t = TempDir::new("ink-recovery-export");
        let file = t.path().join(FILE);
        std::fs::write(&file, "another writer's ink").expect("existing ink");
        let mut pad = Pad::of_page(t.path());
        let mut mark = stroke(25.0);
        mark.line = LineType::Dashed;
        assert!(pad.drawing.add(mark.clone()));
        pad.dirty = true;
        let folder = t.path().join("recovery");
        let first = pad.export_recovery(&folder, "Unsaved title", "<p>Unsaved body</p>").expect("recovery");
        let second = pad.export_recovery(&folder, "Newer title", "Newer body").expect("second recovery");
        assert_ne!(first, second);
        assert_eq!(recovered_file(&first, "title.txt"), "Unsaved title");
        assert_eq!(recovered_file(&first, "page-source.txt"), "<p>Unsaved body</p>");
        assert_eq!(recovered_file(&second, "title.txt"), "Newer title");
        let text = recovered_file(&first, "drawing.svg");
        let (recovered, skipped) = svg::read(&text).expect("editable readings");
        assert_eq!(skipped, 0);
        assert_eq!(recovered.strokes, [mark]);
        assert_eq!(recovered_file(&second, "drawing.svg"), text);
        assert_eq!(std::fs::read_to_string(file).expect("live ink unchanged"), "another writer's ink");
        assert!(pad.dirty);
    }

    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    #[test]
    fn oversized_conflict_ink_has_a_standalone_recovery_path() {
        let t = TempDir::new("oversized-ink-recovery");
        let mut pad = Pad::of_page(t.path());
        let mut mark = Stroke::new(Tool::Pen, Rgb::BLACK, 0.4);
        mark.line = LineType::Dotted;
        mark.dabs = (0..300).map(|x| Dab::new(x as f32 * 33.0, 60.0, 1.0)).collect();
        assert!(pad.drawing.add(mark.clone()));
        let one = svg::write_editable(&pad.drawing).expect("one stroke fits");
        let path_bytes = one.lines().find(|line| line.starts_with("  <path")).expect("one path").len() + 1;
        let strokes = svg::MAX_BYTES / path_bytes + 1;
        for _ in 1..strokes {
            assert!(pad.drawing.add(mark.clone()));
        }
        pad.dirty = true;
        assert!(pad.prepare_copy().is_err(), "oversized ink may not become the editable page");
        let recovered = pad.export_recovery(&t.path().join("recovery"), "Title", "Body").expect("export independent of page limit");
        let picture = recovered_file(&recovered, "drawing.svg");
        assert_eq!(recovered_file(&recovered, "page-source.txt"), "Body");
        assert!(picture.len() > svg::MAX_BYTES);
        assert_eq!(picture.matches("nc:line=\"dotted\"").count(), strokes);
        assert!(picture.ends_with("</svg>\n"));
        assert!(!t.path().join(FILE).exists());
        assert!(pad.dirty);
    }

    #[test]
    fn old_drawing_detection_only_accepts_files_directly_in_assets() {
        assert!(is_old_sheet("assets/drawing-1.svg"));
        assert!(!is_old_sheet("assets/drawing-archive/sheet.svg"));
    }

    /// A hand-drawn box: a wobbly walk round four corners.
    fn hand_box() -> Stroke {
        let corners = [(50.0, 50.0), (250.0, 50.0), (250.0, 150.0), (50.0, 150.0), (52.0, 54.0)];
        let mut s = Stroke::new(Tool::Pen, Rgb(0x20, 0x40, 0xa0), 3.0);
        let mut i = 0usize;
        for w in corners.windows(2) {
            let (a, b): ((f32, f32), (f32, f32)) = (w[0], w[1]);
            let n = (((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt() / 4.0).ceil().max(1.0) as usize;
            for k in 0..n {
                let t = k as f32 / n as f32;
                let wobble = [0.0, 0.8, -0.6, 0.5, -0.9][i % 5];
                i += 1;
                s.dabs.push(Dab::new(a.0 + (b.0 - a.0) * t + wobble * 0.5, a.1 + (b.1 - a.1) * t + wobble, 0.6));
            }
        }
        s
    }

    /// Issue #902: Automatic Shapes turned on with ink picked up redraws the held shapes clean,
    /// in their colour and group, leaves writing alone, and one Undo brings back the hand.
    #[test]
    fn held_shapes_are_redrawn_clean_and_writing_is_left_alone() {
        let t = TempDir::new("ink-shape-held");
        let mut pad = Pad::of_page(t.path());
        let mut boxed = hand_box();
        boxed.group = 7;
        assert!(pad.drawing.add(boxed));
        assert!(pad.drawing.add(stroke(400.0)));
        pad.save().expect("original ink");
        let mut pad = Pad::of_page(t.path());
        // The box as the page keeps it, after the round trip through the file.
        let hand = pad.drawing.strokes[0].clone();
        let other = pad.drawing.strokes[1].clone();
        pad.hold_all();
        assert_eq!(pad.holding(), 2, "everything on the page is picked up");
        assert_eq!(pad.shape_held(), 1, "the box, not the short stroke");
        let clean = &pad.drawing.strokes[0];
        assert_ne!(clean.dabs, hand.dabs, "the box is redrawn");
        assert_eq!((clean.colour, clean.group), (hand.colour, 7), "in its own colour and group");
        assert_eq!(pad.drawing.strokes[1].dabs, other.dabs, "the other stroke is as it was");
        assert_eq!(pad.holding(), 2, "and both stay held");
        assert!(pad.undo());
        assert_eq!(pad.drawing.strokes[0].dabs, hand.dabs, "one Undo brings back the hand-drawn box");
        assert_eq!(Pad::of_page(t.path()).shape_held(), 0, "nothing held, nothing changed");
    }

    #[test]
    fn converting_held_writing_leaves_the_highlighter_in_a_mixed_selection() {
        let t = TempDir::new("ink-mixed-conversion");
        let mut pad = Pad::of_page(t.path());
        assert!(pad.drawing.add(stroke(20.0)));
        let mut highlight = stroke(60.0);
        highlight.tool = Tool::Highlighter;
        assert!(pad.drawing.add(highlight));
        pad.save().expect("original ink");
        let mut pad = Pad::of_page(t.path());
        pad.hold_touching((0.0, 0.0, 120.0, 80.0));
        assert_eq!(pad.holding(), 2);
        assert!(pad.delete_held_writing());
        pad.settle();
        assert_eq!(pad.drawing.strokes.len(), 1);
        assert_eq!(pad.drawing.strokes[0].tool, Tool::Highlighter);
        assert!(pad.undo());
        assert_eq!(pad.drawing.strokes.len(), 2);
    }

    #[test]
    fn escape_leaves_held_ink_selected_when_a_dialog_owns_the_keys() {
        let t = TempDir::new("ink-modal-escape");
        let mut pad = Pad::of_page(t.path());
        assert!(pad.drawing.add(stroke(20.0)));
        pad.hold_touching((0.0, 0.0, 100.0, 80.0));
        let ctx = egui::Context::default();
        let body = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(200.0, 200.0));
        let tokens = crate::theme::Tokens::for_theme(crate::theme::Theme { mode: crate::theme::Mode::Light, accent: crate::theme::Accent::Default });
        let escape = egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        for (modal, held) in [(true, 1), (false, 0)] {
            let input = egui::RawInput { screen_rect: Some(body), events: vec![escape.clone()], ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                held_in_write(ui, body, body.min, &mut pad, 1.0, modal, &tokens);
            });
            out.textures_delta.clear();
            assert_eq!(pad.holding(), held);
        }
    }

    /// Writing a page's ink out as SVG takes time that grows with the page: 80 ms for a page of
    /// 260 strokes. Done when a save was prepared, on the window's thread, it froze the pen for
    /// that long after every stroke. A save is now prepared from a copy of the strokes, and the
    /// file is written out where the save is made, off the window's thread.
    #[test]
    fn a_save_is_prepared_without_writing_the_ink_out() {
        let t = TempDir::new("ink-save-prepared");
        let mut pad = Pad::of_page(t.path());
        // A page well written on: 300 strokes of 80 points each.
        for n in 0..300u16 {
            let mut s = Stroke::new(Tool::Pen, Rgb(0x20, 0x20, 0x20), 2.0);
            for k in 0..80u16 {
                s.dabs.push(Dab::new(f32::from(k) * 3.0, f32::from(n) * 4.0 + (f32::from(k) * 0.3).sin() * 2.0, 0.6));
            }
            pad.drawing.add(s);
        }
        let before = svg_writes();
        let write = pad.prepare_save();
        assert_eq!(svg_writes(), before, "nothing written out on the window's thread");

        let file = write.file.clone();
        let written = std::thread::spawn(move || write.run()).join().expect("the save's thread").expect("written");
        let on_disk = std::fs::read_to_string(&file).expect("the ink file");
        assert_eq!(on_disk, svg::write(&pad.drawing, svg::Flavour::Editable), "the same file as before");
        assert!(written.on_disk());
        pad.apply_save(Ok(written), true).expect("taken in");
        assert!(!pad.dirty, "the saved drawing is the one on disk");
    }

    #[test]
    fn an_ink_encoding_error_leaves_the_previous_file_and_unsaved_edit_in_place() {
        let t = TempDir::new("ink-encoding-error");
        let mut pad = Pad::of_page(t.path());
        assert!(pad.drawing.add(stroke(20.0)));
        pad.save().expect("original ink");
        let before = std::fs::read(t.path().join(FILE)).expect("read original");
        assert!(pad.drawing.add(stroke(100.0)));
        pad.dirty = true;
        let saved = pad.prepare_save().run_with(|_| Err(std::io::Error::other("refused during encoding")));
        assert!(pad.apply_save(saved, true).is_err());
        assert_eq!(std::fs::read(t.path().join(FILE)).expect("old ink file still exists"), before);
        assert!(pad.dirty, "the unsaved edit still needs attention");
        assert_eq!(pad.drawing.strokes.len(), 2, "both strokes are still on the page");
    }

    /// A page of thousands of strokes took seconds a frame when every stroke was handed to the
    /// painter: only the ink on the screen, with a screen's margin round it, is built and painted.
    #[test]
    fn ink_far_off_the_screen_is_neither_built_nor_painted() {
        let t = TempDir::new("ink-off-screen");
        let mut pad = Pad::of_page(t.path());
        // A very long page: 20 strokes at the top, 2,000 far below.
        let line = |y: f32| {
            let mut s = Stroke::new(Tool::Pen, Rgb(0, 0, 0), 2.0);
            s.dabs.push(Dab::new(10.0, y, 0.5));
            s.dabs.push(Dab::new(40.0, y, 1.0));
            s
        };
        for n in 0..20u8 {
            pad.drawing.add(line(40.0 + f32::from(n) * 12.0));
        }
        for n in 0..2000u16 {
            pad.drawing.add(line(20_000.0 + f32::from(n) * 12.0));
        }
        let ctx = egui::Context::default();
        let pen = Pen { pointer: crate::ribbon::Pointer::Write, ..Pen::default() };
        let tokens = crate::theme::Tokens::for_theme(crate::theme::Theme { mode: crate::theme::Mode::Light, accent: crate::theme::Accent::Default });
        let paint = |pad: &mut Pad, scrolled: f32| {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0))), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                let body = egui::Rect::from_min_size(egui::pos2(0.0, -scrolled), vec2(800.0, 50_000.0));
                show(ui, body, body, body.min, pad, pen, 1.0, &tokens, 1.0, false);
            });
            out.textures_delta.clear();
            out.shapes.len()
        };
        let before = stroke_shapes();
        assert_eq!(paint(&mut pad, 0.0), 20, "only the ink on the screen");
        assert_eq!(stroke_shapes() - before, 20, "and only that is built");
        let there = paint(&mut pad, 20_000.0);
        assert!((50..150).contains(&there), "the ink scrolled to, with a margin: {there}");
        assert_eq!(paint(&mut pad, 0.0), 20, "and the top again on the way back");
    }

    /// The page's ink was built afresh, stroke by stroke, in every frame: the more was written
    /// on a page, the slower it got. A finished stroke is built once for a zoom and kept.
    #[test]
    fn a_finished_stroke_is_built_once_and_kept_from_frame_to_frame() {
        let t = TempDir::new("ink-outlines-kept");
        let mut pad = Pad::of_page(t.path());
        for n in 0..20u8 {
            pad.drawing.add(stroke(f32::from(n) * 12.0));
        }
        let ctx = egui::Context::default();
        let pen = Pen { pointer: crate::ribbon::Pointer::Write, ..Pen::default() };
        let tokens = crate::theme::Tokens::for_theme(crate::theme::Theme { mode: crate::theme::Mode::Light, accent: crate::theme::Accent::Default });
        let paint = |pad: &mut Pad, zoom: f32, scrolled: f32| {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0))), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                let body = egui::Rect::from_min_size(egui::pos2(0.0, -scrolled), vec2(800.0, 2000.0));
                show(ui, body, body, body.min, pad, pen, 1.0, &tokens, zoom, false);
            });
            out.textures_delta.clear();
            out.shapes.len()
        };
        let before = stroke_shapes();
        for scrolled in [0.0, 30.0, 60.0] {
            assert_eq!(paint(&mut pad, 1.0, scrolled), 20, "every stroke painted, wherever the page is scrolled to");
        }
        assert_eq!(stroke_shapes() - before, 20, "three frames, and each stroke built once");

        let before = stroke_shapes();
        assert_eq!(paint(&mut pad, 1.5, 0.0), 20);
        assert_eq!(stroke_shapes() - before, 20, "a new zoom builds them again, once");

        let before = stroke_shapes();
        pad.drawing.add(stroke(400.0));
        assert_eq!(paint(&mut pad, 1.5, 0.0), 21);
        assert_eq!(paint(&mut pad, 1.5, 0.0), 21);
        assert_eq!(stroke_shapes() - before, 1, "a new stroke is the only one built");

        // Two strokes the key cannot tell apart, alike but for one point between their ends whose
        // sum comes out the same, are each drawn as themselves.
        let mut a = Stroke::new(Tool::Pen, Rgb(0, 0, 0), 2.0);
        let mut b = Stroke::new(Tool::Pen, Rgb(0, 0, 0), 2.0);
        for (s, middle) in [(&mut a, Dab::new(30.0, 40.0, 0.5)), (&mut b, Dab::new(30.0, 80.0, 1.0))] {
            s.dabs.push(Dab::new(10.0, 10.0, 0.5));
            s.dabs.push(middle);
            s.dabs.push(Dab::new(60.0, 10.0, 0.5));
        }
        assert_eq!(OutlineKey::of(&a, 1.5, 1.0, false), OutlineKey::of(&b, 1.5, 1.0, false), "the key alone cannot tell them apart");
        let only = |stroke: Stroke| {
            let mut pad = Pad::of_page(t.path());
            pad.drawing.add(stroke);
            pad
        };
        let shown = |pad: &mut Pad| {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0))), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                let body = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 2000.0));
                show(ui, body, body, body.min, pad, pen, 1.0, &tokens, 1.5, false);
            });
            out.textures_delta.clear();
            out.shapes.iter().map(|s| s.shape.visual_bounding_rect()).fold(egui::Rect::NOTHING, |a, b| a.union(b))
        };
        let (mut pa, mut pb) = (only(a), only(b));
        let reach_a = shown(&mut pa);
        let reach_b = shown(&mut pb);
        assert!(reach_b.max.y > reach_a.max.y + 30.0, "the second is drawn down to its own middle point: {reach_a:?} vs {reach_b:?}");
        // Kept on one page together, each still draws as itself.
        let mut both = Pad::of_page(t.path());
        both.drawing.add(pa.drawing.strokes[0].clone());
        both.drawing.add(pb.drawing.strokes[0].clone());
        assert!((shown(&mut both).max.y - reach_b.max.y).abs() < 1.0, "the page with both reaches as far as the second");

        // A stroke moved keeps no shape of where it was.
        let before = stroke_shapes();
        for dab in &mut pad.drawing.strokes[0].dabs {
            dab.y += 50.0;
        }
        assert_eq!(paint(&mut pad, 1.5, 0.0), 21);
        assert_eq!(stroke_shapes() - before, 1, "the moved stroke is built again where it is now");
    }

    /// A scrolled page reaches above the part of the window it is shown in, and the ink layer
    /// sits above the ribbon. Ink is cut off where the page's view ends, not where the page
    /// does, or the ink above the view is drawn over the ribbon.
    #[test]
    fn ink_stays_inside_the_part_of_the_page_on_screen() {
        let t = TempDir::new("ink-clipped-to-view");
        let mut pad = Pad::of_page(t.path());
        pad.drawing.add(stroke(100.0));
        let ctx = egui::Context::default();
        let pen = Pen { pointer: crate::ribbon::Pointer::Draw, ..Pen::default() };
        let tokens = crate::theme::Tokens::for_theme(crate::theme::Theme { mode: crate::theme::Mode::Light, accent: crate::theme::Accent::Default });
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0))), ..Default::default() };
        let view = egui::Rect::from_min_max(egui::pos2(0.0, 200.0), egui::pos2(800.0, 600.0));
        let mut out = ctx.run_ui(input, |ui| {
            ui.set_clip_rect(view);
            // The page, scrolled so its top is 300 points above the view.
            let body = egui::Rect::from_min_size(egui::pos2(0.0, -100.0), vec2(800.0, 2000.0));
            show(ui, body, body, body.min, &mut pad, pen, 1.0, &tokens, 1.0, false);
        });
        out.textures_delta.clear();
        assert!(!out.shapes.is_empty(), "the stroke is painted");
        for shape in &out.shapes {
            assert!(view.contains_rect(shape.clip_rect), "ink clipped to {:?}, beyond the view {view:?}", shape.clip_rect);
        }
    }

    /// Runs the ink layer for one frame of `events`, over a 800 x 600 page at the window's corner,
    /// with a pen in hand and `pressure` as the frame's pressure.
    fn frame(ctx: &egui::Context, pad: &mut Pad, events: Vec<egui::Event>, pressure: f32) {
        frame_with(crate::ribbon::Pointer::Draw, ctx, pad, events, pressure);
    }

    fn frame_with(pointer: crate::ribbon::Pointer, ctx: &egui::Context, pad: &mut Pad, events: Vec<egui::Event>, pressure: f32) {
        let input =
            egui::RawInput { events, screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0))), ..Default::default() };
        let pen = Pen { pointer, ..Pen::default() };
        let tokens = crate::theme::Tokens::for_theme(crate::theme::Theme { mode: crate::theme::Mode::Light, accent: crate::theme::Accent::Default });
        let mut out = ctx.run_ui(input, |ui| {
            let body = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0));
            show(ui, body, body, egui::Pos2::ZERO, pad, pen, pressure, &tokens, 1.0, false);
        });
        // egui insists the frame's texture changes are taken; a test has nowhere to put them.
        out.textures_delta.clear();
    }

    fn button(x: f32, y: f32, pressed: bool) -> egui::Event {
        egui::Event::PointerButton { pos: egui::pos2(x, y), button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }
    }

    /// Issue #901: what the eraser rubbed out before a second finger made the press a scroll
    /// comes back, and is no change for undo.
    #[test]
    fn a_dropped_eraser_press_puts_the_ink_back() {
        let t = TempDir::new("ink-drop-rub");
        let mut pad = Pad::of_page(t.path());
        assert!(pad.drawing.add(stroke(100.0)));
        let mut pad = pad.with_kept();
        let before = pad.drawing.strokes.clone();
        let ctx = egui::Context::default();
        let rub = |pad: &mut Pad, event: egui::Event| frame_with(crate::ribbon::Pointer::Erase, &ctx, pad, vec![event], 1.0);
        rub(&mut pad, egui::Event::PointerMoved(egui::pos2(100.0, 40.0)));
        rub(&mut pad, button(100.0, 40.0, true));
        assert!(pad.drawing.strokes.is_empty(), "rubbed out");
        pad.dirty = false;
        assert!(pad.drop_stroke(), "ink came back");
        assert!(pad.dirty, "and is saved again, whatever a save wrote in between");
        rub(&mut pad, button(100.0, 40.0, false));
        assert_eq!(pad.drawing.strokes, before);
        assert!(!pad.settle(), "nothing to undo");
    }

    /// A pen reports its movement far more often than the window draws. Every movement in a frame
    /// is a point of the stroke, not just the last: one point a frame turned a quick curve into
    /// straight lines.
    #[test]
    fn every_movement_in_a_frame_is_a_point_of_the_stroke() {
        let t = TempDir::new("ink-every-move");
        let mut pad = Pad::of_page(t.path());
        let ctx = egui::Context::default();
        frame(&ctx, &mut pad, vec![egui::Event::PointerMoved(egui::pos2(100.0, 100.0))], 1.0);
        frame(&ctx, &mut pad, vec![button(100.0, 100.0, true)], 1.0);
        let moves: Vec<egui::Event> =
            (1..=5).map(|n| egui::Event::PointerMoved(egui::pos2(100.0 + 10.0 * n as f32, 100.0 + (n * n) as f32))).collect();
        frame(&ctx, &mut pad, moves, 1.0);
        frame(&ctx, &mut pad, vec![button(150.0, 125.0, false)], 1.0);
        let stroke = pad.drawing.strokes.last().expect("a stroke");
        let xs: Vec<f32> = stroke.dabs.iter().map(|d| d.x).collect();
        for x in [110.0, 120.0, 130.0, 140.0, 150.0] {
            assert!(xs.iter().any(|got| (got - x).abs() < 0.5), "a point at x = {x}, from a movement inside one frame: {xs:?}");
        }
    }

    /// A pen's pressure comes as touches between its movements (Windows today, Wayland with a
    /// tablet-aware winit); each point keeps the pressure it was made at.
    #[test]
    fn each_point_keeps_the_pressure_of_its_own_movement() {
        let t = TempDir::new("ink-every-move-pressure");
        let mut pad = Pad::of_page(t.path());
        let ctx = egui::Context::default();
        let touch = |x: f32, force: f32| egui::Event::Touch {
            device_id: egui::TouchDeviceId(1),
            id: egui::TouchId(0),
            phase: egui::TouchPhase::Move,
            pos: egui::pos2(x, 100.0),
            force: Some(force),
        };
        frame(&ctx, &mut pad, vec![egui::Event::PointerMoved(egui::pos2(100.0, 100.0))], 1.0);
        frame(&ctx, &mut pad, vec![button(100.0, 100.0, true)], 0.5);
        let events = vec![
            touch(120.0, 0.2),
            egui::Event::PointerMoved(egui::pos2(120.0, 100.0)),
            touch(140.0, 0.8),
            egui::Event::PointerMoved(egui::pos2(140.0, 100.0)),
        ];
        frame(&ctx, &mut pad, events, 0.8);
        frame(&ctx, &mut pad, vec![button(140.0, 100.0, false)], 0.8);
        let stroke = pad.drawing.strokes.last().expect("a stroke");
        let at = |x: f32| stroke.dabs.iter().find(|d| (d.x - x).abs() < 0.5).map(|d| d.pressure);
        assert_eq!(at(120.0), Some(0.2), "the light part of the stroke: {:?}", stroke.dabs);
        assert_eq!(at(140.0), Some(0.8), "the hard part of the stroke: {:?}", stroke.dabs);
    }

    #[test]
    fn a_page_with_no_ink_has_no_ink_file() {
        let t = TempDir::new("ink-layer");
        let page = t.path().to_path_buf();
        let pad = Pad::of_page(&page);
        assert!(pad.is_empty(), "a page nobody has drawn on starts clean");
        assert!(!pad.file.exists(), "and nothing was written to find that out");
        assert!(pad.file.ends_with(FILE), "the ink sits beside the page: {}", pad.file.display());
    }

    #[test]
    fn pending_ink_does_not_recreate_a_moved_page_folder() {
        for drawing in [false, true] {
            let temp = TempDir::new("ink-moved-page");
            let old = temp.path().join("old");
            let new = temp.path().join("moved");
            std::fs::create_dir(&old).expect("page folder");
            let mut pad = Pad::of_page(&old);
            if drawing {
                assert!(pad.drawing.add(stroke(10.0)));
            }
            pad.dirty = true;
            let pending = pad.prepare_save();

            std::fs::rename(&old, &new).expect("move before the ink worker starts");
            let result = pad.apply_save(pending.run(), true);
            assert_eq!(result.expect_err("the save must not be reported as written").kind(), std::io::ErrorKind::NotFound);
            assert!(pad.dirty, "the live edits can be retried or kept as a copy");
            assert!(!old.exists(), "ink must not materialize the old folder");
            assert!(new.is_dir() && !new.join(FILE).exists(), "do not write into a different location by guessing");
        }
    }

    /// Issue #157: an ink file that holds lines with no readings, or that cannot be read at all,
    /// is kept as it was before new ink is written over it, and only once.
    #[test]
    fn ink_that_cannot_all_be_read_is_kept_before_it_is_written_over() {
        let original = "<svg xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M10 10 L50 50\" stroke=\"red\"/></svg>";
        for (label, text) in [("a picture's path", original), ("not an SVG at all", "this is not a drawing")] {
            let t = TempDir::new("ink-keep-original");
            let page = t.path().to_path_buf();
            std::fs::write(page.join(FILE), text).expect("an ink file of someone else's");
            let mut pad = Pad::of_page(&page);
            assert!(pad.incomplete, "{label}: the file holds more than the strokes read from it");

            assert!(pad.drawing.add(stroke(10.0)));
            pad.dirty = true;
            pad.save().expect("saved");
            let kept = pad.kept_original.take().expect("the original was kept");
            assert_eq!(kept, page.join("ink.svg.bak"), "{label}");
            assert_eq!(std::fs::read_to_string(&kept).expect("kept"), text, "{label}: kept as it was");
            assert!(!crate::inkpad::is_old_sheet("ink.svg.bak"));

            // Saving again does not keep another copy: the file is NoteCraft's own now.
            assert!(pad.drawing.add(stroke(20.0)));
            pad.save().expect("saved again");
            assert_eq!(pad.kept_original, None, "{label}");
            assert!(!page.join("ink-2.svg.bak").exists(), "{label}");
        }

        // A file of NoteCraft's own, read whole, is written over as before, with nothing kept.
        let t = TempDir::new("ink-keep-own");
        let page = t.path().to_path_buf();
        let mut pad = Pad::of_page(&page);
        assert!(pad.drawing.add(stroke(10.0)));
        pad.save().expect("saved");
        let mut again = Pad::of_page(&page);
        assert!(!again.incomplete);
        assert!(again.drawing.add(stroke(30.0)));
        again.save().expect("saved");
        assert_eq!(again.kept_original, None);
        assert!(!page.join("ink.svg.bak").exists());
    }

    #[test]
    fn ink_is_written_beside_the_page_and_comes_back_as_strokes() {
        let t = TempDir::new("ink-layer-save");
        let page = t.path().to_path_buf();
        let mut pad = Pad::of_page(&page);
        assert!(pad.drawing.add(stroke(10.0)));
        pad.dirty = true;
        pad.save().expect("saved");
        assert!(page.join(FILE).exists(), "the file appeared the moment it was drawn on");

        let again = Pad::of_page(&page);
        assert_eq!(again.strokes(), 1);
        assert_eq!(again.flat, 0, "with its readings, so it can still be changed");
        let back = again.drawing.strokes.first().expect("one");
        assert_eq!(back.colour, Rgb(0xd0, 0x21, 0x21));
        assert_eq!(back.dabs.len(), 2);
        assert!((back.dabs[1].pressure - 1.0).abs() < 0.01, "and its pressure");

        // Saved as a picture it is beside the ink, and holds no readings.
        let plain = again.save_plain().expect("plain");
        assert!(plain.ends_with("ink-picture.svg"));
        let text = std::fs::read_to_string(&plain).expect("read");
        assert!(text.contains("<path"), "the picture is there");
        assert!(!text.contains("nc:dabs"), "but the readings are not");

        // Issue #158: saved again, the picture goes into a file of its own, and whatever was
        // already under the usual name is kept as it was.
        std::fs::write(&plain, "OWNER'S UNRELATED FILE").expect("the owner's file");
        let second = again.save_plain().expect("plain again");
        assert!(second.ends_with("ink-picture-2.svg"), "{}", second.display());
        assert_eq!(std::fs::read_to_string(&plain).expect("kept"), "OWNER'S UNRELATED FILE");
        assert!(std::fs::read_to_string(&second).expect("read").contains("<path"));
        assert!(again.save_plain().expect("third").ends_with("ink-picture-3.svg"));
    }

    #[test]
    fn ink_outside_the_old_sheet_is_saved_and_reloaded_at_its_page_coordinates() {
        let t = TempDir::new("ink-layer-unbounded");
        let page = t.path().to_path_buf();
        let mut pad = Pad::of_page(&page);
        let mut outside = Stroke::new(Tool::Pen, Rgb(0xd0, 0x21, 0x21), 4.0);
        outside.add(Dab::new(-64.0, 1200.0, 0.6));
        outside.add(Dab::new(-24.0, 1240.0, 1.0));
        assert!(pad.drawing.add(outside));
        pad.dirty = true;
        pad.save().expect("save open canvas ink");

        let reloaded = Pad::of_page(&page);
        assert_eq!(reloaded.strokes(), 1);
        let (x0, y0, x1, y1) = (
            reloaded.drawing.view_x,
            reloaded.drawing.view_y,
            reloaded.drawing.view_x + reloaded.drawing.width,
            reloaded.drawing.view_y + reloaded.drawing.height,
        );
        assert!(x0 < 0.0 && x1 >= SHEET_W, "viewBox retains negative and original coordinates: {x0}..{x1}");
        assert!(y0 <= 0.0 && y1 > SHEET_H, "viewBox grows beyond the old sheet: {y0}..{y1}");
        assert_eq!(reloaded.drawing.strokes[0].dabs[0].x, -64.0);
        assert_eq!(reloaded.drawing.strokes[0].dabs[1].y, 1240.0);
    }

    /// A stroke added as the pen adds one: a change, which undo can take back once it settles.
    fn draw(pad: &mut Pad, s: Stroke) {
        assert!(pad.drawing.add(s));
        pad.touched = true;
        pad.dirty = true;
        pad.settle();
    }

    /// Issue #156: ink that was on the page when it was opened is where the page starts. Undo
    /// with nothing done since has nothing to take back, and leaves it alone.
    #[test]
    fn undo_after_opening_a_page_leaves_its_ink_alone() {
        let t = TempDir::new("ink-undo-baseline");
        let page = t.path().to_path_buf();
        let mut first = Pad::of_page(&page);
        draw(&mut first, stroke(10.0));
        first.save().expect("saved");

        let mut reopened = Pad::of_page(&page);
        assert_eq!(reopened.strokes(), 1);
        assert!(!reopened.can_undo(), "nothing has been done since the page was opened");
        assert!(!reopened.undo());
        assert_eq!(reopened.strokes(), 1, "the saved stroke is still there");

        draw(&mut reopened, stroke(30.0));
        assert!(reopened.undo(), "a stroke drawn now can be taken back");
        assert_eq!(reopened.strokes(), 1, "back to the stroke the page was opened with, and no further");
        assert!(!reopened.undo());
    }

    /// Issue #155: what undo took back, redo puts back, until something new is done.
    #[test]
    fn redo_puts_back_what_undo_took() {
        let t = TempDir::new("ink-redo");
        let mut pad = Pad::of_page(t.path());
        draw(&mut pad, stroke(10.0));
        draw(&mut pad, stroke(20.0));
        assert!(!pad.can_redo());

        assert!(pad.undo() && pad.undo());
        assert_eq!(pad.strokes(), 0);
        assert!(pad.can_redo());
        assert!(pad.redo());
        assert_eq!(pad.strokes(), 1);
        assert!(pad.redo());
        assert_eq!(pad.strokes(), 2, "both strokes are back, in order");
        assert!(!pad.redo(), "and nothing more");
        assert!(pad.undo(), "what redo put back can be taken back again");
        assert_eq!(pad.strokes(), 1);

        draw(&mut pad, stroke(40.0));
        assert!(!pad.can_redo(), "a new stroke starts a new branch");
        assert!(!pad.redo());
        assert_eq!(pad.strokes(), 2);
    }

    /// Issue #793: a pencil looked like a thin grey pen. Its ink is now grainy inside the line:
    /// the mesh's ink varies in strength along and across the stroke, while a pen's stays even,
    /// and the same stroke draws the same grain every time.
    #[test]
    fn a_pencil_stroke_is_grainy_inside_and_a_pen_stroke_is_even() {
        use notecraft_ink::{Dab, Rgb, Stroke, Tool};
        let line = |tool| {
            let mut s = Stroke::new(tool, Rgb(40, 40, 40), 6.0);
            for i in 0..=60 {
                #[allow(clippy::cast_precision_loss)]
                s.dabs.push(Dab { x: 10.0 + i as f32 * 3.0, y: 50.0, pressure: 0.6 });
            }
            s
        };
        let alphas = |stroke: &Stroke| {
            let Some(egui::Shape::Mesh(mesh)) = super::scaled_shape(stroke, 1.0, false, 1.0) else { panic!("a ribbon mesh") };
            let mut seen: Vec<u8> = mesh.vertices.iter().map(|v| v.color.a()).filter(|a| *a > 0).collect();
            seen.sort_unstable();
            seen.dedup();
            seen
        };
        let pen = alphas(&line(Tool::Pen));
        assert_eq!(pen.len(), 1, "a pen's ink is one even strength: {pen:?}");
        let pencil = alphas(&line(Tool::Pencil));
        assert!(pencil.len() > 20, "a pencil's ink varies with the paper's grain: {} strengths", pencil.len());
        let (lightest, darkest) = (pencil[0], pencil[pencil.len() - 1]);
        assert!(f32::from(lightest) < f32::from(darkest) * 0.6, "light specks beside dark ones: {lightest}..{darkest}");
        assert_eq!(alphas(&line(Tool::Pencil)), pencil, "the same stroke draws the same grain again");
    }

    #[test]
    fn rubbing_a_page_clean_takes_the_file_away_again() {
        let t = TempDir::new("ink-layer-clean");
        let page = t.path().to_path_buf();
        let mut pad = Pad::of_page(&page);
        draw(&mut pad, stroke(10.0));
        pad.save().expect("saved");
        assert!(page.join(FILE).exists());

        assert!(pad.undo());
        pad.save().expect("saved again");
        assert!(!page.join(FILE).exists(), "a page rubbed clean keeps no empty file");
        assert!(!pad.undo(), "and there is nothing more to take back");
        pad.save().expect("saving nothing is not an error");
    }

    #[test]
    fn a_damaged_ink_file_opens_as_an_empty_page_rather_than_failing() {
        let t = TempDir::new("ink-layer-junk");
        let page = t.path().to_path_buf();
        std::fs::write(page.join(FILE), "this is not a drawing").expect("write");
        let pad = Pad::of_page(&page);
        assert!(pad.is_empty(), "nothing was read, and nothing broke");
        assert!(pad.drawing.width >= 1.0 && pad.drawing.height >= 1.0);
    }

    #[test]
    fn dark_colourless_ink_is_drawn_light_on_a_dark_page() {
        use super::shown_colour;
        assert_eq!(shown_colour(Rgb(0, 0, 0), true), Rgb(255, 255, 255), "black reads on a dark page");
        assert_eq!(shown_colour(Rgb(0x40, 0x40, 0x40), true), Rgb(0xbf, 0xbf, 0xbf), "so does dark grey");
        assert_eq!(shown_colour(Rgb(0, 0, 0), false), Rgb(0, 0, 0), "a light page keeps black ink black");
        // Colour, or a grey light enough to read already, is kept.
        for kept in [Rgb(0xd0, 0x21, 0x21), Rgb(0x1f, 0x3a, 0x93), Rgb(0x80, 0x80, 0x80), Rgb(0xff, 0xdd, 0x33)] {
            assert_eq!(shown_colour(kept, true), kept, "{kept:?}");
        }
    }
}
