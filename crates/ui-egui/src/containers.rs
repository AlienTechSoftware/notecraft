//! The page as a sheet of containers, the level between the page and its paragraphs.
//!
//! OneNote puts boxes on a page and the writer puts them where they like. NoteCraft keeps
//! the blocks themselves in reading order in the page's own file, and the boxes are a layer
//! over them: a place, a width, and how many blocks each one holds
//! ([`notecraft_model::container`]). So a page is still the same document anywhere else,
//! and the arrangement travels in the page's metadata.
//!
//! What this module does: draws each container where it belongs, lets one be moved by its
//! handle and resized by its right edge, and says when either changed so the page can be
//! written back.
//!
//! A container can also be selected, by a click on its handle or a right click anywhere in it.
//! Selecting it selects everything in it: the whole box is shaded, and Delete (the key, or the
//! item on its right-click menu) takes the box away together with the blocks it holds. Cut and
//! Copy put those blocks on the clipboard as Markdown.

use crate::floating::{self, Glyph};
use crate::pageedit::{self, Caret, Changed};
use crate::ribbon::Act;
use crate::ribbon_icons::Mark;
use crate::theme::Tokens;
use egui::{Id, Key, Pos2, Rect, Sense, Ui, pos2, vec2};
use notecraft_formats::markdown::Block;
use notecraft_model::{Container, container};

/// The height of the bar at the top of a container, which is what it is dragged by. Wide
/// enough to hit without aiming: a thin strip is what makes dragging feel unreliable.
const HANDLE: f32 = 14.0;
/// How wide the strip on the right edge is, for resizing. Same reason.
const GRIP: f32 = 10.0;
/// The gap between a container's edge and the words inside it.
pub(crate) const PAD: f32 = 6.0;
/// Interactive size in screen points, independent of the page zoom.
const IMAGE_HANDLE_TARGET: f32 = 20.0;
const INITIAL_PAGE_LINES: f32 = 20.0;

/// Width for an unarranged page's single default container, in page coordinates.
pub fn responsive_default_width(available_width: f32, zoom: f32) -> f32 {
    (available_width / zoom - 2.0 * PAD).max(container::MIN_WIDTH)
}
const EMPTY_LINE_HEIGHT: f32 = 22.0;
const TRAILING_LINE_HEIGHT: f32 = 22.0;

/// Which container is selected. Kept in the ui's own store, as the page's menu keeps its place.
fn selected_id() -> Id {
    Id::new("container-selected")
}

fn selected_image_id() -> Id {
    Id::new("image-selected")
}

fn selected_object_id() -> Id {
    Id::new("embedded-object-selected")
}

/// Selects an embedded object on the page, as a click on it would, from outside the page (for a
/// finding of Review > Check Accessibility, issue #520).
pub fn select_object(ctx: &egui::Context, page: &std::path::Path, block: usize, kind: &str) {
    let key = page.to_string_lossy().into_owned();
    ctx.data_mut(|d| d.insert_temp(selected_object_id(), (block, kind.to_string(), key)));
}

/// Lets go of every box, picture and embedded object selected on the page, as a press away from
/// them does: Draw > Select's press on a stroke selects that stroke alone.
pub fn let_go_of_selection(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        d.remove::<(usize, String)>(selected_id());
        d.remove::<(Vec<usize>, String)>(group_id());
        d.remove::<(usize, String, String)>(selected_object_id());
        d.remove::<(usize, String)>(selected_image_id());
    });
}

pub fn selected_image(ctx: &egui::Context, page: &std::path::Path) -> Option<usize> {
    selected_object(ctx, page).and_then(|(i, kind)| (kind == "image").then_some(i))
}

pub fn selected_object(ctx: &egui::Context, page: &std::path::Path) -> Option<(usize, String)> {
    let key = page.to_string_lossy();
    ctx.data(|d| d.get_temp::<(usize, String, String)>(selected_object_id())).filter(|(_, _, on)| *on == key).map(|(i, kind, _)| (i, kind))
}

/// Where the selected container's menu is open, if it is.
fn menu_id() -> Id {
    Id::new("container-menu")
}

fn claimed_id() -> Id {
    Id::new("container-took-right-click")
}

/// The container that had words selected in it before any button went down. A text box moves
/// its selection to the pointer the moment a button is pressed, right button included, so by the
/// time the right click is complete the words are no longer selected and cannot be asked.
fn words_id() -> Id {
    Id::new("container-words-selected")
}

/// What the ribbon's Cut or Copy asked of the selected container (1 copy, 2 cut), until the next frame
/// takes it. The container does it as it does Ctrl+C and Ctrl+X, so there is one way to take a box.
fn ribbon_clip_id() -> Id {
    Id::new("container-ribbon-clipboard")
}

/// Asks the selected container to be copied or cut, as the ribbon's Cut and Copy buttons do.
pub fn ask_clipboard(ctx: &egui::Context, cut: bool) {
    ctx.data_mut(|d| d.insert_temp(ribbon_clip_id(), if cut { 2u8 } else { 1u8 }));
    ctx.request_repaint();
}

/// The container that is selected on `page`, if there is one. The selection is kept with the
/// page it was made on: another page opened since has nothing selected, rather than inheriting
/// a box number and a Delete key that would take a box out of a page nobody picked from.
pub fn selected(ctx: &egui::Context, page: &std::path::Path) -> Option<usize> {
    let key = page.to_string_lossy();
    ctx.data(|d| d.get_temp::<(usize, String)>(selected_id())).filter(|(_, on)| *on == key).map(|(i, _)| i)
}

/// The boxes a selection box picked on `page`, in order: more than one, moved and deleted
/// together. One box picked that way is simply the selected box ([`selected`]).
pub fn selected_group(ctx: &egui::Context, page: &std::path::Path) -> Vec<usize> {
    let key = page.to_string_lossy();
    ctx.data(|d| d.get_temp::<(Vec<usize>, String)>(group_id())).filter(|(_, on)| *on == key).map(|(g, _)| g).unwrap_or_default()
}

/// Every box selected on `page`: the group a selection box picked, or the one selected box.
pub fn selected_boxes(ctx: &egui::Context, page: &std::path::Path) -> Vec<usize> {
    let group = selected_group(ctx, page);
    if group.is_empty() { selected(ctx, page).into_iter().collect() } else { group }
}

/// Selects these boxes on `page` (#738): more than one is a group picked together, one is the
/// selected box, none lets go of the boxes.
pub fn select_boxes(ctx: &egui::Context, page: &std::path::Path, picked: &[usize]) {
    let key = page.to_string_lossy().into_owned();
    ctx.data_mut(|d| match picked {
        [] => {
            d.remove::<(Vec<usize>, String)>(group_id());
            d.remove::<(usize, String)>(selected_id());
        }
        [one] => {
            d.remove::<(Vec<usize>, String)>(group_id());
            d.insert_temp(selected_id(), (*one, key));
        }
        many => {
            d.remove::<(usize, String)>(selected_id());
            d.insert_temp(group_id(), (many.to_vec(), key));
        }
    });
}

/// Widen the picked set without losing the explicit target of a box menu already open.
pub(crate) fn expand_selection(ctx: &egui::Context, page: &std::path::Path, picked: &[usize]) {
    let menu_target = selected(ctx, page).filter(|i| picked.contains(i) && ctx.data(|d| d.get_temp::<Pos2>(menu_id()).is_some()));
    select_boxes(ctx, page, picked);
    if let Some(i) = menu_target {
        ctx.data_mut(|d| d.insert_temp(selected_id(), (i, page.to_string_lossy().into_owned())));
    }
}

/// The most a picked set can move left or up without any box crossing the page origin.
pub(crate) fn minimum_shift(boxes: &[Container], picked: &[usize]) -> (f32, f32) {
    picked.iter().filter_map(|&i| boxes.get(i)).fold((f32::NEG_INFINITY, f32::NEG_INFINITY), |(x, y), b| (x.max(-b.x), y.max(-b.y)))
}

/// The boxes grouped with box `i` (#738), itself among them, when there are two or more; empty
/// when it is in no group or alone in its group, which is then not a group of boxes to select.
fn grouped_with(boxes: &[Container], i: usize) -> Vec<usize> {
    let Some(g) = boxes.get(i).map(|b| b.group).filter(|g| *g != 0) else { return Vec::new() };
    let members: Vec<usize> = (0..boxes.len()).filter(|j| boxes.get(*j).is_some_and(|b| b.group == g)).collect();
    if members.len() > 1 { members } else { Vec::new() }
}

/// The selection box being drawn, on screen, while it is drawn: the ink layer outlines the
/// writing it would take.
pub fn selection_preview(ctx: &egui::Context) -> Option<Rect> {
    ctx.data(|d| d.get_temp::<Rect>(selection_preview_id()))
}

fn selection_preview_id() -> Id {
    Id::new("containers-selection-preview")
}

fn group_id() -> Id {
    Id::new("containers-selected-group")
}

/// Where a selection box being dragged over open paper started, in page points, with its page.
fn selection_box_id() -> Id {
    Id::new("containers-selection-box")
}

/// The pictures, by block, that share a box with other blocks and so can be taken out of it
/// (issue #481). By block, not source: two copies of one picture are two pictures. Written every
/// frame the boxes are drawn; the picture's menu reads it to offer Take out of box.
pub fn unboxable_id() -> Id {
    Id::new("containers-unboxable")
}

/// A picture, by block, that its menu asked to be taken out of its box (issue #481): the next frame
/// the boxes are drawn it is lifted out where it stands, as a drag would, without moving. It is
/// lifted only if that block is still a picture sharing a box.
pub fn unbox_request_id() -> Id {
    Id::new("containers-unbox-request")
}

/// Whether the picture in `block` shares a box with other blocks, as last drawn.
pub fn can_unbox(ctx: &egui::Context, block: usize) -> bool {
    ctx.data(|d| d.get_temp::<Vec<usize>>(unboxable_id())).is_some_and(|all| all.contains(&block))
}

/// The boxes, by number, whose edges were drawn the last frame the page was drawn: the pointer
/// in one, the caret in one, one being dragged or selected. Kept so scripts and tests can see what
/// the page shows.
fn edges_id() -> Id {
    Id::new("containers-edges-shown")
}

/// How the page is laid out (File > Options), put in the frame's data by the window before the
/// boxes are drawn. Where it is not there, as in a test of the boxes alone, each is its default.
pub fn page_prefs_id() -> Id {
    Id::new("containers-page-prefs")
}

fn page_prefs(ui: &Ui) -> crate::backstage::PagePrefs {
    ui.data(|d| d.get_temp::<crate::backstage::PagePrefs>(page_prefs_id())).unwrap_or_default()
}

/// Which boxes showed their edges the last frame the boxes were drawn.
pub fn edges_shown(ctx: &egui::Context) -> Vec<usize> {
    ctx.data(|d| d.get_temp::<Vec<usize>>(edges_id())).unwrap_or_default()
}

/// True when a container took this frame's right click, so the page's own menu stays shut.
pub fn took_right_click(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<u64>(claimed_id())) == Some(ctx.cumulative_pass_nr())
}

/// Marks this frame's right click as claimed by a container or context menu, so the page's own
/// menu stays shut.
pub fn claim_right_click(ctx: &egui::Context) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(claimed_id(), pass));
}

// A remembered index is gone at the removed position and shifts down after it.
fn index_after_removal(index: usize, removed: usize) -> Option<usize> {
    (index != removed).then_some(index - usize::from(index > removed))
}

/// Takes container `at` off the page together with the blocks it holds. False, and nothing
/// changed, when there is no such container or the counts do not fit the blocks.
pub fn remove_container(blocks: &mut Vec<Block>, boxes: &mut Vec<Container>, at: usize) -> bool {
    if at >= boxes.len() {
        return false;
    }
    let range = container::blocks_of(boxes, at);
    if range.end > blocks.len() {
        return false;
    }
    log::debug!("REMOVE_CONTAINER: i={} blocks={:?}", at, range);
    blocks.drain(range);
    boxes.remove(at);
    true
}

/// Takes container `left` off the page when the caret has left it and nothing was written in
/// it: every block it holds is a blank line. This is what OneNote does with a box that was
/// clicked into and then abandoned, or whose words were all deleted (issue #21).
///
/// A box with any words, picture, maths, table or ink in it stays, and so does one the caret
/// is still in. A box left holding no block at all, which Backspace at the start of its last
/// line leaves, goes too. The caret, if it is in a box after this one, moves up with its
/// block. Returns the blocks that went (none, for a box that held none), so what is kept
/// against block numbers can be moved up too.
/// Whether nothing in `range` keeps its box: a box clicked into with nothing written in it.
/// Emoji, a to-do box and a library style are something, made on purpose
/// ([`crate::preview::keeps_its_box`]).
fn holds_nothing(blocks: &[Block], range: &std::ops::Range<usize>) -> bool {
    blocks.get(range.clone()).is_some_and(|held| held.iter().all(|b| !crate::preview::keeps_its_box(b)))
}

pub fn drop_if_blank(blocks: &mut Vec<Block>, boxes: &mut Vec<Container>, caret: &mut Option<Caret>, left: usize) -> Option<std::ops::Range<usize>> {
    let range = container::blocks_of(boxes, left);
    if left >= boxes.len() || range.end > blocks.len() {
        return None;
    }
    if caret.as_ref().is_some_and(|c| range.contains(&c.block)) {
        return None;
    }
    // A box marked on purpose (emoji, a to-do, a library style) is kept with no words in it.
    if blocks[range.clone()].iter().any(crate::preview::keeps_its_box) {
        return None;
    }
    if !remove_container(blocks, boxes, left) {
        return None;
    }
    if let Some(c) = caret.as_mut()
        && c.block >= range.end
    {
        c.block -= range.len();
    }
    log::debug!("DROP_BLANK_BOX: i={left} blocks={range:?}");
    Some(range)
}

/// What a frame of the canvas did.
#[derive(Default)]
pub struct Moved {
    /// A copy the page asked for: the HTML and its plain text. The window puts it on the
    /// clipboard it holds, and falls back to plain text when that fails.
    pub copy: Option<(String, String)>,
    pub changed: Changed,
    /// True when a container was moved, resized, added or removed.
    pub boxes: bool,
    /// The top left of the page's own area, so a script can work out where a box is drawn.
    pub origin: egui::Pos2,
    /// What the box's menu asked for besides its own Cut, Copy and Delete: the page's entries
    /// (Paste, Table, Link and the rest), which the window runs once this frame's borrow is over.
    pub acts: Vec<Act>,
    /// True when the justified paragraphs were renumbered, because a box's line was put in
    /// before them or a blank box before them went ([`drop_if_blank`]). The window writes
    /// them into the page's file.
    pub justified: bool,
    /// How far down the page, in page points, the containers reach.
    pub bottom: f32,
    /// Where each box was drawn, in page points from the page's top left, handle and all: what
    /// Collect All (issue #23) gathers.
    pub frames: Vec<Rect>,
    /// Editable text in the ink view that can receive a deliberate finger tap.
    pub(crate) touch_targets: Vec<Rect>,
    /// The block and character under the tap, if it landed on editable text.
    pub(crate) touch_caret: Option<(usize, usize)>,
    /// How far right of the page's left edge, in page points, the containers reach: the page's
    /// sideways scroll bar (issue #188) reaches that far.
    pub right: f32,
    /// How far left of the page's left edge, in page points, the containers reach: nothing on a
    /// left-to-right page, and on a right-to-left one as far as its boxes lie past that edge.
    pub left: f32,
    /// How wide each box was drawn, in page points: its own width, or more when what it holds
    /// (a table) is wider than that. Drawn only; the page's arrangement is not changed by it.
    pub shown_widths: Vec<f32>,
    /// A selection box let go this frame, on screen: the window picks up the ink it touches.
    pub selection_box: Option<Rect>,
    /// A selection box began this frame: the window lets go of the ink it held.
    pub selection_started: bool,
    /// How far, in page points, the selected boxes were dragged this frame: ink picked up with
    /// them follows.
    pub selected_shift: Option<(f32, f32)>,
}

/// On a right-to-left page a box's place is counted from the page's right edge (owner,
/// 2026-12-29), as its lines and tables are: `x` is how far the box's right side is from it.
/// The boxes are mirrored into left-to-right places for drawing and handling, and back after,
/// so the page file keeps the same numbers and a left-to-right page is untouched.
fn mirror(boxes: &mut [Container], room: f32) {
    for b in boxes.iter_mut() {
        b.x = room - b.x - b.width;
    }
}

/// What [`mirror`] does to the boxes, done to what a frame reports: a sideways shift turns round,
/// and a box's frame is measured from the other edge.
fn mirror_report(out: &mut Moved, room: f32) {
    if let Some((dx, _)) = out.selected_shift.as_mut() {
        *dx = -*dx;
    }
    for f in &mut out.frames {
        *f = Rect::from_min_max(pos2(room - f.max.x, f.min.y), pos2(room - f.min.x, f.max.y));
    }
}

/// How wide the page's own area is, in page points, which a right-to-left page counts from.
fn room(ui: &Ui, zoom: f32) -> f32 {
    ui.available_rect_before_wrap().width() / zoom.max(0.01)
}

/// Draws the page as containers. `boxes` is adjusted in place when one is dragged, resized
/// or added, and when the blocks inside one are split or joined.
#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut Ui,
    blocks: &mut Vec<Block>,
    boxes: &mut Vec<Container>,
    caret: &mut Option<Caret>,
    page_dir: &std::path::Path,
    t: &Tokens,
    page: Option<notecraft_model::Dir>,
    cols: &mut notecraft_model::tablecols::Widths,
    justified: &mut notecraft_model::justify::Justified,
    across: &mut Option<pageedit::Across>,
    shown_title: &str,
    zoom: f32,
    snap: Option<f32>,
    scrollbar: Option<Rect>,
) -> Moved {
    if !page.is_some_and(notecraft_model::Dir::is_rtl) {
        return show_placed(ui, blocks, boxes, caret, page_dir, t, page, cols, justified, across, shown_title, zoom, snap, scrollbar);
    }
    let room = room(ui, zoom);
    mirror(boxes, room);
    let mut out = show_placed(ui, blocks, boxes, caret, page_dir, t, page, cols, justified, across, shown_title, zoom, snap, scrollbar);
    out.left = boxes.iter().map(|b| b.x).fold(0.0, f32::min);
    mirror(boxes, room);
    mirror_report(&mut out, room);
    out
}

fn show_placed(
    ui: &mut Ui,
    blocks: &mut Vec<Block>,
    boxes: &mut Vec<Container>,
    caret: &mut Option<Caret>,
    page_dir: &std::path::Path,
    t: &Tokens,
    page: Option<notecraft_model::Dir>,
    cols: &mut notecraft_model::tablecols::Widths,
    justified: &mut notecraft_model::justify::Justified,
    across: &mut Option<pageedit::Across>,
    shown_title: &str,
    zoom: f32,
    snap: Option<f32>,
    scrollbar: Option<Rect>,
) -> Moved {
    let mut out = Moved::default();
    // File > Options: whether a new page's date box fits its date, and whether a box started by a
    // click on the paper is outlined before anything is written in it.
    let prefs = page_prefs(ui);
    let fit_date = prefs.fit_date_box;
    let area = ui.available_rect_before_wrap();
    out.origin = area.min;
    // Held Alt places a box freely while snapping is on (issue #79).
    let snap = snap.filter(|step| *step > 0.0 && !ui.input(|i| i.modifiers.alt));
    let fitted = container::fit(boxes, blocks.len(), (area.width() / zoom - 2.0 * PAD).max(container::MIN_WIDTH));
    if fitted != *boxes {
        // Issue #18: the arrangement did not account for the blocks, so it was thrown away and
        // replaced by one box. Something changed the blocks without changing the boxes.
        log::warn!(
            "FIT_COLLAPSE: boxes={} counted={} blocks={} -> one box {:?}",
            boxes.len(),
            boxes.iter().map(|c| c.blocks).sum::<usize>(),
            blocks.len(),
            fitted.first()
        );
    }
    *boxes = fitted;
    for (i, c) in boxes.iter().enumerate().filter(|(_, c)| c.blocks == 0) {
        log::debug!("EMPTY_BOX: i={i} pos=({:.0},{:.0}) width={:.0} holds no block", c.x, c.y, c.width);
    }

    // A box with nothing in it is only ever the cursor's place (issue #21, and a click on open
    // paper): one the cursor is not in goes, however that came about. Something may have taken the
    // cursor away in the very frame its place was noted (an insert, a dialog, a selection box), or
    // an older build saved one into the page. Left, it was an invisible box that could still be
    // picked and saved. Last first, so the numbers of the ones still to look at hold.
    let page_key = page_dir.to_string_lossy().into_owned();
    let caret_box_now = caret.as_ref().and_then(|c| container::place(boxes, c.block)).map(|(i, _)| i);
    let picked: std::collections::HashSet<_> = selected_boxes(ui.ctx(), page_dir).into_iter().collect();
    for left in (0..boxes.len()).rev() {
        if caret_box_now == Some(left) || picked.contains(&left) {
            continue;
        }
        if let Some(gone) = drop_if_blank(blocks, boxes, caret, left) {
            log::debug!("BLANK_BOX_GONE: i={left} blocks={gone:?}");
            let kept: Vec<_> = selected_boxes(ui.ctx(), page_dir).into_iter().filter_map(|i| index_after_removal(i, left)).collect();
            select_boxes(ui.ctx(), page_dir, &kept);
            out.changed.columns |= cols.remove_blocks(gone.clone());
            out.justified |= justified.remove_blocks(gone);
            out.changed.blocks = true;
            out.changed.caret = true;
            out.boxes = true;
            ui.ctx().request_repaint();
        }
    }

    // Which container the caret is in, so that a block added or removed inside it is
    // counted against the right one.
    let caret_box = caret.as_ref().and_then(|c| container::place(boxes, c.block)).map(|(i, _)| i);
    let before = blocks.len();
    let mut bottom = area.min.y;
    let mut right = area.min.x;
    // How far down the boxes with something in them reach: where "below everything" is. A blank
    // box (the cursor's place on open paper) is not counted.
    let mut filled_bottom = area.min.y;

    // The selection, and the menu that goes with it. A container that has gone (the page
    // was changed under it) cannot stay selected.
    let mut sel = selected(ui.ctx(), page_dir).filter(|i| boxes.get(*i).is_some_and(|b| !b.background));
    // The boxes a selection box picked (more than one), and where their frames are drawn.
    let mut group: Vec<usize> = selected_group(ui.ctx(), page_dir).into_iter().filter(|i| boxes.get(*i).is_some_and(|b| !b.background)).collect();
    let mut group_frames: Vec<Rect> = Vec::new();
    let mut group_shift: Option<(usize, f32, f32)> = None;
    let mut menu_at = ui.data(|d| d.get_temp::<Pos2>(menu_id()));
    let mut sel_frame: Option<Rect> = None;
    let mut delete_at: Option<usize> = None;
    let mut delete_object: Option<usize> = None;
    // An empty box that was clicked: it has no words to answer a click, so the click starts some.
    let mut start_in: Option<usize> = None;
    // A new page's box clicked below its date: the words start on a line under the date.
    let mut start_under_date: Option<usize> = None;
    let right_click = ui.input(|i| i.pointer.secondary_clicked());
    let pointer = ui.ctx().pointer_latest_pos();
    let mut opened_now = false;
    let words_in = ui.data(|d| d.get_temp::<(usize, usize, usize, usize)>(words_id()));
    let object_clicked = ui.data_mut(|d| d.remove_temp::<(usize, String)>(crate::preview::object_clicked_id()));
    let object_double_clicked = ui.data_mut(|d| d.remove_temp::<(usize, String)>(crate::preview::object_double_clicked_id()));
    ui.data_mut(|d| d.remove::<Vec<(usize, Rect, String)>>(crate::preview::object_hits_id()));
    ui.data_mut(|d| d.remove::<Vec<crate::preview::RenderedImage>>(crate::preview::rendered_images_id()));
    ui.data_mut(|d| d.remove::<Vec<(usize, f32)>>(pageedit::after_picture_tops_id()));
    ui.data_mut(|d| d.remove::<Vec<(usize, f32, f32, f32)>>(pageedit::block_tops_id()));
    // A picture taken hold of while it shares its box with other blocks: the box is split so
    // the picture has one of its own, which is what a picture is moved by. Done after the
    // boxes are drawn, because it renumbers them.
    let mut lift_picture: Option<PictureLift> = None;
    // Take out of box, picked in the picture's menu last frame, and the pictures it can be
    // offered for this frame.
    let unbox_asked = ui.data_mut(|d| d.remove_temp::<usize>(unbox_request_id()));
    let mut unboxable: Vec<usize> = Vec::new();
    let mut object_sel = selected_object(ui.ctx(), page_dir).filter(|(block, _)| !in_background(boxes, *block));
    let resize_owns_drag = object_sel.as_ref().is_some_and(|(block, kind)| {
        image_can_resize(kind)
            && ui
                .ctx()
                .dragged_id()
                .or_else(|| ui.ctx().drag_stopped_id())
                .is_some_and(|id| (0..8).any(|handle| id == image_resize_id(ui, page_dir, *block, handle)))
    });
    if resize_owns_drag {
        *caret = None;
        *across = None;
    }
    // Ctrl and a click, while something is selected, adds the box clicked or takes it out of the
    // selection, as in OneNote: the click does not also put the caret in its words or pick up a
    // picture in it. What the click would have done is undone once the boxes are drawn.
    let ctrl_click = ui.input(|i| {
        i.events.iter().find_map(|e| match e {
            egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers }
                if modifiers.command || modifiers.ctrl =>
            {
                Some(*pos)
            }
            _ => None,
        })
    });
    let ctrl_toggle = ctrl_click.filter(|_| sel.is_some() || !group.is_empty() || crate::inkpad::held_area(ui.ctx()).is_some());
    let (sel_before, group_before, caret_before, object_before) = (sel, group.clone(), caret.clone(), object_sel.clone());
    // The click finishes when the button comes up, a frame or more later: until then what it
    // does to the caret and the pictures is undone too.
    let ctrl_click_id = Id::new("containers-ctrl-click");
    let ctrl_clicking = ctrl_toggle.is_some() || ui.data(|d| d.get_temp::<bool>(ctrl_click_id)).unwrap_or(false);
    // Selection must never rewrite the page arrangement. Image hit-testing is visual state;
    // the persisted container geometry changes only after an actual drag or resize.
    // The open paper: the whole page area, made first so that every box and every block, which
    // are made after it, sit on top of it and take their own clicks. A click that reaches it
    // landed on no box at all.
    //
    // The paper goes on past the page's right edge, as far as the canvas shows (issue #65): boxes
    // can be dragged out there, and since the canvas scrolls sideways a click there is as much a
    // click on open paper as one on the page. Only the click target is wider; the page's own
    // layout, which the space under the boxes is allocated in, keeps the page's width.
    let open_right = ui.clip_rect().max.x.max(area.max.x);
    // And down as far as the window shows: the page scrolls, and `area` is about one view tall
    // from the top of the scrolled page, so once it was scrolled the paper beside a tall box ran
    // out partway down the window.
    let open_bottom = (area.min.y + area.height().min(20_000.0)).max(ui.clip_rect().max.y);
    let paper = ui.interact(Rect::from_min_max(area.min, pos2(open_right, open_bottom)), ui.id().with("open-paper"), Sense::click());
    let selection_was_up = sel.is_some() || menu_at.is_some() || !group.is_empty();
    // The press can dismiss a selected box one frame before the release completes the click.
    let paper_press_id = ui.id().with(("paper-press-dismisses-selection", &page_key));
    if ui.input(|i| i.pointer.primary_pressed()) {
        ui.data_mut(|d| d.insert_temp(paper_press_id, selection_was_up));
    }
    let paper_click_only_dismisses = selection_was_up || ui.data(|d| d.get_temp::<bool>(paper_press_id).unwrap_or_default());
    // A page with nothing on it shows nothing, which looks like a page that did not load. Say what
    // to do: the paper takes a click, and the words start where it was made.
    if blocks.is_empty() && caret.is_none() {
        ui.painter().text(
            pos2(area.min.x + PAD + 14.0, area.min.y + 30.0),
            egui::Align2::LEFT_TOP,
            "Click anywhere on the page to start writing.",
            egui::FontId::proportional(14.0),
            t.muted,
        );
    }
    // With no containers there is no child editor to own the empty page. Give
    // the whole available sheet one topmost hit target so the first click can
    // create the first box, including on a page whose last box was deleted.
    if boxes.is_empty() {
        let empty_area = Rect::from_min_size(area.min, vec2(area.width(), area.height().max(260.0)));
        ui.allocate_rect(empty_area, Sense::hover());
        let empty_paper =
            ui.interact(Rect::from_min_max(empty_area.min, pos2(open_right, empty_area.max.y)), ui.id().with("open-paper-empty"), Sense::click());
        if empty_paper.clicked()
            && !paper_click_only_dismisses
            && let Some(at) = empty_paper.interact_pointer_pos()
        {
            let where_ = paper_spot(at, area, zoom);
            start_a_box(blocks, boxes, caret, where_, paper_room(area, zoom));
            out.changed.caret = true;
            out.changed.blocks = true;
            out.boxes = true;
            ui.ctx().request_repaint();
        }
        if empty_paper.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
        }
        return out;
    }
    let mut frames: Vec<Rect> = Vec::with_capacity(boxes.len());
    let mut edges: Vec<usize> = Vec::new();

    let backgrounds = paint_background_boxes(ui, area, blocks, boxes, page_dir, t, page, zoom);

    for (i, background) in backgrounds.into_iter().enumerate() {
        let Some(b) = boxes.get(i).copied() else { continue };
        let range = container::blocks_of(boxes, i);
        let image_object = range.len() == 1 && blocks.get(range.start).is_some_and(block_has_image);
        let standalone_image = range.len() == 1 && matches!(blocks.get(range.start), Some(Block::Image { .. }));
        let contains_image = blocks.get(range.clone()).is_some_and(|held| held.iter().any(block_has_image));
        log::trace!(
            "CONTAINER: i={} pos=({:.0},{:.0}) width={:.0} blocks={:?} image_object={} contains_image={}",
            i,
            b.x,
            b.y,
            b.width,
            range,
            image_object,
            contains_image
        );
        // Positions and widths are stored in page-space points, like the content. Scale them
        // together so the outline remains attached to its text as the page zooms.
        // The first block's header sits above the box's bar, so the box reserves that row.
        let first_drawn = range.clone().find(|&n| blocks.get(n).is_some() && !pageedit::is_title_echo(blocks, n, shown_title));
        let head = if first_drawn.is_some() { crate::block_emoji::HEADER_ROW * zoom } else { 0.0 };
        let at = pos2(area.min.x + b.x * zoom, area.min.y + b.y * zoom + head);
        // A background box's picture was drawn behind the page above. It is not a block to select,
        // move or type into: only its right-click menu is reached, through the recorded picture.
        if let Some(frame) = background {
            out.shown_widths.push(b.width);
            frames.push(Rect::NOTHING);
            bottom = bottom.max(frame.max.y);
            right = right.max(frame.max.x);
            filled_bottom = filled_bottom.max(frame.max.y);
            continue;
        }
        if let Some(first) = first_drawn {
            let row = Rect::from_min_size(pos2(at.x + PAD * zoom, at.y - head), vec2(b.width * zoom, head));
            let mut head_ui = ui.new_child(egui::UiBuilder::new().max_rect(row));
            let emoji = blocks[first].emoji().to_vec();
            if let Some(next) = crate::block_emoji::header(&mut head_ui, page_dir, first, &emoji, true, zoom) {
                blocks[first].set_emoji(next);
                out.changed.blocks = true;
            }
        }
        let pad = PAD * zoom;
        let handle = HANDLE * zoom;
        let grip_width = (GRIP * zoom).max(GRIP);
        let editing = caret.as_ref().is_some_and(|c| range.contains(&c.block));

        // A place kept behind the words for the selection's shading, filled in below once the
        // box's size is known. Shading painted after the words washes them out.
        // A place for the box's own colour and paper, under everything else of it (owner,
        // 2026-12-28): the words flow over the lines, as they do on the page's own paper.
        let backdrop = ui.painter().add(egui::Shape::Noop);
        let shading = ui.painter().add(egui::Shape::Noop);
        // The blocks of this container, drawn in a column of its own width.
        let inner = Rect::from_min_size(pos2(at.x + pad, at.y + handle), vec2(b.width * zoom, 0.0));
        let mut child =
            ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(inner.min, vec2(b.width * zoom, area.height()))).layout(*ui.layout()));
        child.set_width(b.width * zoom);
        // The gap egui leaves between one block and the next grows with the page like
        // everything else on it: left as it was, it was the same few screen points at every zoom,
        // so the page's blocks crept against its ink as it was zoomed.
        child.spacing_mut().item_spacing.y *= zoom;
        // The header of the first block is already drawn above the bar, so the blocks skip it.
        ui.data_mut(|d| d.insert_temp(crate::block_emoji::box_first_header_id(), first_drawn));
        let changed = pageedit::show_blocks(
            &mut child,
            blocks,
            caret,
            page_dir,
            t,
            page,
            range.clone(),
            cols,
            justified,
            across,
            shown_title,
            zoom,
            !resize_owns_drag,
        );
        ui.data_mut(|d| d.remove::<Option<usize>>(crate::block_emoji::box_first_header_id()));
        out.changed.blocks |= changed.blocks;
        out.changed.caret |= changed.caret;
        out.changed.columns |= changed.columns;
        out.justified |= changed.justified;
        if let Some(mark) = changed.mark {
            out.acts.push(Act::Mark(mark));
        }
        if changed.link.is_some() {
            out.changed.link = changed.link;
        }
        if changed.select_object.is_some() {
            out.changed.select_object = changed.select_object;
        }
        // A double-click on a diagram or an equation opens its source (pageedit.rs): picking it in
        // the same frame would take the caret straight back out, so the source never opened
        // (issue #1326).
        let opening = |block: &usize, kind: &str| source_on_double_click(kind) && object_double_clicked.as_ref().is_some_and(|(b, _)| b == block);
        if let Some((block, kind)) = object_clicked.as_ref().filter(|(block, kind)| range.contains(block) && !opening(block, kind)) {
            object_sel = Some((*block, kind.clone()));
            sel = None;
            *caret = None;
            out.changed.caret = true;
            log::debug!("embedded object selected: container={i} block={block} kind={kind}");
            // The second click of a double-click lands on the object the first one picked, which
            // egui does not count as a double-click, so the two are timed here.
            if kind == "image" || source_on_double_click(kind) {
                let now = ui.input(|input| input.time);
                let prior = ui.data(|data| data.get_temp::<(usize, f64)>(crate::preview::object_click_state_id()));
                let is_double = prior.is_some_and(|(previous, at)| previous == *block && now - at <= 0.75);
                if is_double {
                    ui.data_mut(|data| data.remove::<(usize, f64)>(crate::preview::object_click_state_id()));
                    if source_on_double_click(kind) {
                        // Its source opens: the caret goes in, and it is no longer picked.
                        object_sel = None;
                        *caret = blocks.get(*block).map(|b| crate::pageedit::Caret {
                            block: *block,
                            text: crate::pageedit::caret_text(b),
                            focus: true,
                            selection: (0, 0),
                            place: None,
                            cell: None,
                            span: None,
                            inline: None,
                        });
                    } else if let Some(href) = blocks.get(*block).and_then(|block| crate::preview::object_link(block, page_dir)) {
                        out.changed.link = Some(href);
                    }
                } else {
                    ui.data_mut(|data| data.insert_temp(crate::preview::object_click_state_id(), (*block, now)));
                }
            }
        }
        if let Some((block, _)) = object_double_clicked.as_ref().filter(|(block, _)| range.contains(block))
            && let Some(href) = blocks.get(*block).and_then(|block| crate::preview::object_link(block, page_dir))
        {
            out.changed.link = Some(href);
        }
        let used = container_content_height(blocks, &range, child.min_rect().height().max(18.0), zoom, fit_date);
        // Words wrap to the box, but a table keeps its columns' widths. The box is drawn wide
        // enough to hold what it has, so a table does not stick out past its edge; its border,
        // move bar and resize edge follow. Only the drawing grows: writing the wider width into
        // the page here would change a page just by opening it, and would fix the width of a page
        // that has not been arranged yet, which follows the window instead.
        let content_width = child.min_rect().width();
        let width = if zoom > 0.0 && content_width > b.width * zoom + 0.5 { content_width / zoom } else { b.width };
        out.shown_widths.push(width);
        // The move handle sits above the content frame, so it can never cover its top border.
        let frame_at = pos2(at.x, at.y + handle);
        let frame = Rect::from_min_size(frame_at, vec2(width * zoom + 2.0 * pad, (used + pad).max(b.min_height.unwrap_or(0.0) * zoom)));
        if b.paper.is_some() || b.colour.is_some() {
            ui.painter().set(backdrop, egui::Shape::Vec(box_backdrop(t, &b, frame, zoom)));
        }
        frames.push(frame);
        bottom = bottom.max(frame.max.y);
        right = right.max(frame.max.x);
        let holds_nothing = holds_nothing(blocks, &range);
        if !holds_nothing {
            filled_bottom = filled_bottom.max(frame.max.y);
        }

        // A new page's box holds only its date and is drawn tall, as OneNote's first note area is.
        // Below the date there was no block to take a click, so the space looked ready for
        // writing and swallowed what was typed (issue #148). A click there starts a line under
        // the date.
        if range.len() == 1 && pageedit::is_page_stamp(blocks, range.start) {
            let under_date = Rect::from_min_max(pos2(frame.min.x, child.min_rect().max.y), frame.max);
            if under_date.height() > 0.0 {
                let start = ui.interact(under_date, ui.id().with(("container-under-date", i)), Sense::click());
                if start.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
                }
                if start.clicked() {
                    start_under_date = Some(i);
                }
            }
        }
        let hovered = ui.rect_contains_pointer(frame);
        // A box with nothing in it has no block under the pointer, so a click inside it went
        // nowhere and no caret appeared. The whole of it, below the handle, is a place to start
        // writing: the click gives it a line and puts the caret there.
        if range.is_empty() {
            let hole = frame;
            let start = ui.interact(hole, ui.id().with(("container-start", i)), Sense::click());
            if start.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
            }
            if start.clicked() {
                start_in = Some(i);
            }
        }
        // The handle along the top and the grip down the right edge. Both widgets exist on
        // every frame, whether or not they are drawn: a widget that comes and goes with the
        // pointer loses the drag the moment the pointer leaves it, which is what made
        // moving a box feel like it slipped out of the hand.
        // A standalone picture behaves like an object rather than a text container: the
        // whole frame is its move target, so the user does not have to find a tiny title bar.
        // Pictures own their visible rectangle. The parent container must not also claim that
        // rectangle: two overlapping interactions made a picture click intermittently select the
        // whole page/container instead of the picture.
        let drawn_image_rect = standalone_image
            .then(|| {
                ui.data(|data| data.get_temp::<Vec<(usize, Rect, String)>>(crate::preview::object_hits_id()))
                    .and_then(|hits| hits.iter().find(|(block, _, kind)| *block == range.start && kind == "image").map(|(_, rect, _)| *rect))
            })
            .flatten();
        let image_rect = drawn_image_rect.unwrap_or_else(|| Rect::from_min_size(inner.min, vec2(b.width * zoom, 480.0 * zoom)));
        let pointer_on_resize_handle = image_object
            && object_sel.as_ref().is_some_and(|(block, kind)| *block == range.start && image_can_resize(kind))
            && pointer.is_some_and(|p| resize_handle_rects(image_rect).iter().any(|rect| rect.contains(p)));
        // Only when something was pressed: written every frame, it was a line in the log for every
        // picture on the page sixty times a second, which at the debug level was most of a frame.
        if contains_image && ui.input(|i| i.pointer.any_pressed()) {
            log::debug!(
                "image candidate: container={i} blocks={}..{} standalone={} frame={:?} image_rect={:?} pointer={:?}",
                range.start,
                range.end,
                image_object,
                frame,
                image_rect,
                pointer
            );
        }
        // Keyed by the block, not the box: a picture lifted out of a shared box lands in a box
        // with another number, and a drag in progress has to find the same widget there.
        let image_hit = image_object.then(|| {
            ui.interact(image_rect, ui.id().with(("image-object", range.start)), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::Move)
        });
        // A picture's (>) is drawn whether or not the picture is selected. A click on the (>) is a click off
        // the picture, which would deselect it and close the menu before it opens.
        // Embedded pictures too: each image in the box, at the rectangle the layout reports for it.
        let object_hits = ui.data(|d| d.get_temp::<Vec<(usize, Rect, String)>>(crate::preview::object_hits_id())).unwrap_or_default();
        for block in range.clone() {
            let Some(Block::Image { src, .. }) = blocks.get(block) else { continue };
            // Only raster pictures get the (>). An attachment card is not a picture and keeps its own clicks.
            let raster = std::path::Path::new(src)
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| ["png", "jpg", "jpeg", "gif", "webp", "bmp"].iter().any(|ext| e.eq_ignore_ascii_case(ext)));
            if !raster {
                continue;
            }
            let Some(rect) = object_hits.iter().find(|(at, _, kind)| *at == block && kind == "image").map(|(_, rect, _)| *rect) else {
                continue;
            };
            // The detected-text overlay is painted for every picture that has it shown, selected or not.
            if crate::image_text::showing(ui.ctx(), page_dir, block)
                && let Some(picture) = notecraft_store::assets::picture_path(page_dir, src)
            {
                let boxes = crate::image_text::read_boxes(&picture);
                if let Ok((w, h)) = image::image_dimensions(&picture) {
                    crate::image_text::paint(ui.painter(), rect, [w, h], &boxes, t.accent);
                }
            }
            if let Some(picture) = notecraft_store::assets::picture_path(page_dir, src) {
                crate::image_text::menu(ui, rect, page_dir, block, &picture, src, &mut out.acts, t);
            }
        }
        // A picture among other blocks in one box (a page that was never arranged is one box
        // holding everything). It is moved by its body like any picture, which takes it out of
        // the box into one of its own where it stands; see `lift_picture` below.
        if !image_object && range.len() > 1 {
            let hits = ui.data(|d| d.get_temp::<Vec<(usize, Rect, String)>>(crate::preview::object_hits_id())).unwrap_or_default();
            for (block, rect, _) in hits
                .iter()
                .filter(|(block, _, kind)| kind == "image" && range.contains(block) && matches!(blocks.get(*block), Some(Block::Image { .. })))
            {
                let on_handle = object_sel.as_ref().is_some_and(|(selected, _)| selected == block)
                    && pointer.is_some_and(|p| resize_handle_rects(*rect).iter().any(|handle| handle.contains(p)));
                let body =
                    ui.interact(*rect, ui.id().with(("image-object", *block)), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::Move);
                if on_handle {
                    continue;
                }
                if body.clicked() || body.secondary_clicked() || body.dragged() {
                    if body.clicked() {
                        picture_clicked(ui, blocks, page_dir, *block, &mut out.changed.link);
                    }
                    if !body.secondary_clicked() && b.group != 0 {
                        if !body.dragged() || !group.contains(&i) {
                            group = grouped_with(boxes, i);
                        }
                        sel = Some(i);
                        object_sel = None;
                    } else {
                        object_sel = Some((*block, "image".to_string()));
                        sel = None;
                    }
                    *caret = None;
                    out.changed.caret = true;
                    log::debug!("picture in a shared box hit: container={i} block={block}");
                }
                // A printout page brings the rest of its printout along. When the printout is
                // all the box holds, the box itself is what moves.
                let printout = printout_blocks(blocks, &range, *block);
                let lifted = printout.clone().unwrap_or(*block..*block + 1);
                // The whole of what is lifted, as drawn: every page and the card above them.
                let drawn = || hits.iter().filter(|(b, ..)| lifted.contains(b)).fold(*rect, |all, (_, r, _)| all.union(*r));
                if printout.as_ref() != Some(&range) {
                    unboxable.push(*block);
                    if lift_picture.is_none() && unbox_asked == Some(*block) {
                        lift_picture = Some(PictureLift { container: i, block: *block, blocks: lifted.clone(), rect: drawn(), drag: false });
                    }
                }
                if printout.as_ref() == Some(&range) || boxes.get(i).is_some_and(|b| b.group != 0) {
                    if body.dragged() {
                        let pull = scroll_at_edges(ui, area.min.y, zoom);
                        let persistent_group = boxes.get(i).is_some_and(|box_| box_.group != 0);
                        if persistent_group {
                            if !group.contains(&i) {
                                group = grouped_with(boxes, i);
                            }
                            sel = Some(i);
                            object_sel = None;
                            *caret = None;
                            out.changed.caret = true;
                        }
                        let (min_dx, min_dy) = minimum_shift(boxes, if persistent_group { &group } else { &[] });
                        if let Some(c) = boxes.get_mut(i) {
                            let old = *c;
                            let to = moved_to(ui, picture_grab_id(ui, *block), area.min, (old.x, old.y), body.drag_started(), zoom, pull, snap);
                            *c = old.at(to.0.max(old.x + min_dx), to.1.max(old.y + min_dy));
                            if persistent_group {
                                let delta = (c.x - old.x, c.y - old.y);
                                group_shift = Some((i, delta.0, delta.1));
                                out.selected_shift = Some(delta);
                            }
                        }
                        out.boxes = true;
                    }
                } else if body.drag_started() && lift_picture.is_none() {
                    let rect = drawn();
                    lift_picture = Some(PictureLift { container: i, block: *block, blocks: lifted, rect, drag: true });
                }
            }
        }
        if let Some(response) = &image_hit
            && !pointer_on_resize_handle
            && (response.clicked() || response.secondary_clicked() || response.dragged())
        {
            if response.clicked() {
                picture_clicked(ui, blocks, page_dir, range.start, &mut out.changed.link);
            }
            if !response.secondary_clicked() && b.group != 0 {
                if !response.dragged() || !group.contains(&i) {
                    group = grouped_with(boxes, i);
                }
                sel = Some(i);
                object_sel = None;
            } else {
                object_sel = Some((range.start, "image".to_string()));
                sel = None;
            }
            *caret = None;
            out.changed.caret = true;
            log::debug!("image hit: container={i} block={}", range.start);
        }
        if let Some(response) = &image_hit
            && (response.hovered() || response.clicked() || response.dragged())
        {
            log::debug!(
                "image interaction: container={i} block={} hovered={} clicked={} dragged={} selected={:?}",
                range.start,
                response.hovered(),
                response.clicked(),
                response.dragged(),
                object_sel
            );
        }
        let bar = Rect::from_min_size(at, vec2(frame.width(), handle));
        // A box with nothing in it is only where the cursor was put: it is not drawn, so it has no
        // strip to move it by and no edge to size it from either. While the caret is in it the box
        // is drawn, so a block made by clicking on the paper is seen as one and its strip and edge
        // work like any box's, unless File > Options turns that off: then it is only the caret
        // until something is written in it.
        // File > Options can hide every box's frame (#832): then a new box is not outlined either.
        let outlined_empty = editing && prefs.outline_new_boxes && prefs.show_containers;
        let inert = holds_nothing && !outlined_empty;
        let move_enabled = !image_object && !inert;
        let move_sense = if move_enabled { Sense::click_and_drag() } else { Sense::hover() };
        let size_sense = if inert { Sense::hover() } else { Sense::DRAG };
        let drag = ui.interact(bar, ui.id().with(("container-move", i)), move_sense);
        let drag = if !move_enabled {
            drag
        } else {
            drag.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::Button,
                    ui.is_enabled(),
                    sel == Some(i) || group.contains(&i),
                    crate::tl_id!("ui.select_note_container"),
                )
            });
            drag.on_hover_cursor(egui::CursorIcon::Move)
        };
        // The content frame starts below the move strip, so the side grip cannot cover it.
        let edge = Rect::from_min_max(pos2(frame.max.x - grip_width, frame.min.y), frame.max);
        let grip = ui.interact(edge, ui.id().with(("container-size", i)), size_sense);
        let grip = if inert { grip } else { grip.on_hover_cursor(egui::CursorIcon::ResizeHorizontal) };

        // A click or right click on the handle selects the container, as in OneNote. A right
        // click on the words belongs to the words: the page's menu opens and the box stays
        // as it was.
        let words_selected = words_in.is_some_and(|w| w.0 == i);
        // A right click on selected words: the text box is about to forget the selection, so
        // ask for it back. The page's own menu opens, and its Cut, Copy and the toolbar's Bold
        // find the words where they were.
        if right_click
            && words_selected
            && pointer.is_some_and(|p| frame.contains(p))
            && let Some((_, block_at, primary, secondary)) = words_in
        {
            let restore_id = pageedit::restore_selection_id(ui.ctx());
            ui.data_mut(|d| d.insert_temp(restore_id, (block_at, primary, secondary)));
        }
        let image_right_click = image_hit.as_ref().is_some_and(|response| response.secondary_clicked());
        let right_here = move_enabled && right_click && pointer.is_some_and(|p| bar.contains(p)) && !words_selected && !image_right_click;
        if drag.clicked() || right_here {
            // One box picked by its strip is the selection, not the group a selection box may
            // have made of it, unless the box is grouped (#738): then the boxes grouped with it
            // come too, and the window picks up the ink grouped with them.
            group = grouped_with(boxes, i);
            sel = Some(i);
            *caret = None;
            object_sel = None;
            out.changed.caret = true;
        }
        if right_here {
            log::debug!("container {}: right-clicked, selected={:?}", i, sel);
            menu_at = pointer;
            opened_now = true;
            claim_right_click(ui.ctx());
        }
        let is_sel = sel == Some(i);
        if let Some((block, kind)) = object_sel.as_ref().filter(|(block, kind)| range.contains(block) && !image_can_resize(kind)) {
            let hits = ui.data(|d| d.get_temp::<Vec<(usize, Rect, String)>>(crate::preview::object_hits_id())).unwrap_or_default();
            let object_rect = hits.iter().find(|(at, _, _)| at == block).map(|(_, rect, _)| *rect).unwrap_or(image_rect);
            log::debug!("embedded object affordance: block={block} kind={kind} rect={object_rect:?}");
            ui.painter().rect_stroke(object_rect, 1.0 * zoom, egui::Stroke::new(1.5 * zoom, t.accent), egui::StrokeKind::Inside);
        }
        if let Some(response) = &image_hit
            && response.dragged()
            && !resize_owns_drag
        {
            let d = response.drag_delta();
            let pull = scroll_at_edges(ui, area.min.y, zoom);
            let persistent_group = boxes.get(i).is_some_and(|box_| box_.group != 0);
            if persistent_group {
                if !group.contains(&i) {
                    group = grouped_with(boxes, i);
                }
                sel = Some(i);
                object_sel = None;
                *caret = None;
                out.changed.caret = true;
            }
            let (min_dx, min_dy) = minimum_shift(boxes, if persistent_group { &group } else { &[] });
            if let Some(c) = boxes.get_mut(i) {
                let old = *c;
                let to = moved_to(ui, picture_grab_id(ui, range.start), area.min, (old.x, old.y), response.drag_started(), zoom, pull, snap);
                *c = old.at(to.0.max(old.x + min_dx), to.1.max(old.y + min_dy));
                if persistent_group {
                    let delta = (c.x - old.x, c.y - old.y);
                    group_shift = Some((i, delta.0, delta.1));
                    out.selected_shift = Some(delta);
                }
            }
            out.boxes = true;
            log::debug!("image moved: container={i} block={} delta={d:?}", range.start);
        }
        if group.contains(&i) {
            group_frames.push(frame.union(Rect::from_min_size(at, vec2(frame.width(), HANDLE * zoom))));
            ui.painter().set(shading, egui::Shape::rect_filled(frame, 3.0, t.row_selected));
            ui.painter().rect_stroke(frame, 3.0 * zoom, egui::Stroke::new(1.5 * zoom, t.accent), egui::StrokeKind::Inside);
        }
        if is_sel {
            // Its strip is part of it: a press there drags the selection, it does not let go.
            sel_frame = Some(frame.union(bar));
            // Everything in the box is selected: shade it all, behind the words.
            ui.painter().set(shading, egui::Shape::rect_filled(frame, 3.0, t.row_selected));
            ui.painter().rect_stroke(frame, 3.0 * zoom, egui::Stroke::new(1.5 * zoom, t.accent), egui::StrokeKind::Inside);
        }

        // Drawn only when the pointer is in the container, the caret is in it, or it is
        // being dragged, the way a container shows its edges in OneNote. The drag strip sits
        // above the frame, so the pointer on the strip counts as in the container: moving up
        // onto it to drag the box used to make the edges and the strip itself vanish.
        let busy = drag.dragged() || grip.dragged();
        let hovered = hovered || drag.hovered() || grip.hovered();
        let focused = drag.has_focus();
        // With note containers hidden (#832), the pointer or the caret in a box draws nothing round it.
        // A box picked by its strip, or being moved or sized, still shows where it is.
        let framed = prefs.show_containers || busy || is_sel || focused;
        // A box with nothing in it and no caret is only a place and shows no edges. Once the caret is in it,
        // the edges and the strip are drawn, so a block made by clicking on the paper is seen as a block.
        if (hovered || focused || editing || busy || is_sel) && framed && (!holds_nothing || outlined_empty) {
            edges.push(i);
            log::trace!("render: i={} image_object={} hovered={} editing={} busy={} is_sel={}", i, image_object, hovered, editing, busy, is_sel);
            // Skip faint stroke for images; the selection affordance shows the picture boundary
            if !image_object {
                log::trace!("draw faint stroke for non-image");
                ui.painter().rect_stroke(frame, 3.0 * zoom, egui::Stroke::new(1.0 * zoom, t.container_border), egui::StrokeKind::Inside);
            }
            // Images: affordance is drawn in selection block above (on object_rect, the picture rect)
            if !image_object {
                let fill = if is_sel || drag.dragged() {
                    t.row_selected
                } else if drag.hovered() {
                    t.row_hover
                } else {
                    t.faint
                };
                ui.painter().rect_filled(bar, 3.0 * zoom, fill);
                if focused {
                    ui.painter().rect_stroke(bar, 3.0 * zoom, egui::Stroke::new(1.0, t.accent), egui::StrokeKind::Inside);
                }
                for n in 0..3 {
                    let c = pos2(bar.center().x + (n as f32 - 1.0) * 5.0, bar.center().y);
                    ui.painter().circle_filled(c, 1.2, if drag.hovered() || busy || is_sel { t.text } else { t.muted });
                }
            }
            // The column may be wider than its picture. Its right edge still resizes the
            // container, while an edge on the selected picture resizes the picture itself.
            if (is_sel || grip.hovered() || grip.dragged()) && edge.height() >= 8.0 {
                let mark = Rect::from_center_size(edge.center(), vec2(3.0, 8.0));
                ui.painter().rect_filled(mark, 1.5, if grip.hovered() || grip.dragged() { t.accent } else { t.muted });
            }
        }
        // A grouped box dragged by its strip without being picked first takes its group along
        // (#738), from the first frame of the drag.
        if drag.drag_started() && !group.contains(&i) && boxes.get(i).is_some_and(|b| b.group != 0) {
            group = grouped_with(boxes, i);
            sel = Some(i);
            *caret = None;
            object_sel = None;
            out.changed.caret = true;
        }
        if drag.drag_started() || drag.dragged() || drag.drag_stopped() {
            let phase = if drag.drag_started() {
                "start"
            } else if drag.drag_stopped() {
                "stop"
            } else {
                "move"
            };
            log::debug!(
                "CONTAINER_MOVE_EVENT: phase={phase} container={i} pointer={:?} bar={bar:?} zoom={zoom:.3} delta_screen={:?}",
                ui.ctx().pointer_latest_pos(),
                drag.drag_delta()
            );
        }
        if drag.dragged() {
            let d = drag.drag_delta();
            let pull = scroll_at_edges(ui, area.min.y, zoom);
            let (min_dx, min_dy) = minimum_shift(boxes, if group.contains(&i) { &group } else { &[] });
            if let Some(c) = boxes.get_mut(i) {
                let old = *c;
                let (requested_x, requested_y) =
                    moved_to(ui, ui.id().with(("grab", i)), area.min, (old.x, old.y), drag.drag_started(), zoom, pull, snap);
                let moved = old.at(requested_x.max(old.x + min_dx), requested_y.max(old.y + min_dy));
                log::debug!(
                    "CONTAINER_MOVE: container={i} delta_screen=({:.2},{:.2}) delta_page=({:.2},{:.2}) old=({:.2},{:.2}) requested=({requested_x:.2},{requested_y:.2}) stored=({:.2},{:.2}) clamped_x={} clamped_y={}",
                    d.x,
                    d.y,
                    d.x / zoom,
                    d.y / zoom,
                    old.x,
                    old.y,
                    moved.x,
                    moved.y,
                    moved.x != requested_x,
                    moved.y != requested_y
                );
                if group.contains(&i) {
                    group_shift = Some((i, moved.x - old.x, moved.y - old.y));
                }
                if group.contains(&i) || sel == Some(i) {
                    out.selected_shift = Some((moved.x - old.x, moved.y - old.y));
                }
                *c = moved;
            }
            out.boxes = true;
        }
        if grip.dragged() {
            if let Some(c) = boxes.get_mut(i) {
                // The right edge is what snaps. It starts from the edge as drawn, so a box drawn
                // wider than its own width, to hold a table, follows the pointer from there.
                let (right, _) = dragged_to(
                    ui,
                    ui.id().with(("snap-size", i)),
                    (c.x + c.width.max(width), 0.0),
                    egui::vec2(grip.drag_delta().x / zoom, 0.0),
                    grip.drag_started(),
                    snap,
                );
                *c = c.sized(right - c.x);
            }
            out.boxes = true;
        }
    }

    // Register the selected picture's handles after the boxes. A neighbouring text box
    // can share the screen space of a corner, but the visible handle owns that drag.
    if let Some((block, kind)) = &object_sel
        && image_can_resize(kind)
        && let Some(rect) = ui.data(|data| {
            data.get_temp::<Vec<(usize, Rect, String)>>(crate::preview::object_hits_id())
                .and_then(|hits| hits.into_iter().find(|(index, _, kind)| index == block && image_can_resize(kind)).map(|(_, rect, _)| rect))
        })
    {
        ui.painter().rect_stroke(rect, zoom, egui::Stroke::new(1.5 * zoom, t.accent), egui::StrokeKind::Inside);
        if let Some((index, _)) = container::place(boxes, *block)
            && let Some(picture) = blocks.get_mut(*block)
            && resize_picture(ui, page_dir, *block, rect, picture, &mut boxes[index], zoom, t)
        {
            out.changed.blocks = true;
            out.boxes = true;
            ui.ctx().request_repaint();
        }
    }

    // A picture taken hold of in a box shared with other blocks: the box becomes up to three, the
    // blocks before it, the picture, and the blocks after it. Each stays where it was drawn, so
    // nothing on the page jumps; the picture's box is then moved with the pointer, in this same
    // frame, so even a quick flick of the mouse takes it along. From the next frame it is a box
    // holding one picture, and the drag goes on in the code above.
    ui.data_mut(|d| d.insert_temp(unboxable_id(), unboxable));
    if let Some(lift) = lift_picture
        && delete_at.is_none()
        && delete_object.is_none()
        && start_in.is_none()
        && start_under_date.is_none()
        && ctrl_toggle.is_none()
        && let Some(whole) = boxes.get(lift.container).copied()
    {
        let range = container::blocks_of(boxes, lift.container);
        if range.len() > lift.blocks.len() && range.start <= lift.blocks.start && lift.blocks.end <= range.end {
            let next_top = ui
                .data(|d| d.get_temp::<Vec<(usize, f32)>>(pageedit::after_picture_tops_id()))
                .and_then(|tops| tops.iter().find(|(block, _)| *block == lift.blocks.end).map(|(_, y)| *y));
            let (parts, picture_at) = lift_out(whole, range, lift.blocks.clone(), area.min, zoom, lift.rect, next_top);
            boxes.splice(lift.container..=lift.container, parts);
            let picture_box = lift.container + picture_at;
            // Taken out from the menu, the picture stays where it is drawn; dragged, it goes with
            // the pointer.
            if lift.drag
                && let Some(c) = boxes.get_mut(picture_box)
            {
                let pull = scroll_at_edges(ui, area.min.y, zoom);
                let to = moved_to(ui, picture_grab_id(ui, lift.block), area.min, (c.x, c.y), true, zoom, pull, snap);
                *c = c.at(to.0, to.1);
            }
            // Boxes were renumbered: what was picked by number is let go, the picture is what is
            // picked now.
            sel = None;
            group.clear();
            group_shift = None;
            menu_at = None;
            out.selected_shift = None;
            out.boxes = true;
            log::debug!("picture lifted out of its box: container={} block={} into box {picture_box}", lift.container, lift.block);
            ui.ctx().request_repaint();
        }
    }

    // Ctrl+C and Ctrl+X on a selected box, as the menu's Cut and Copy: the whole of it goes on the
    // clipboard. With the caret in some words they are those words', and the text box takes them.
    if let Some(i) = sel
        && caret.is_none()
        && !ui.ctx().egui_wants_keyboard_input()
    {
        // The window's own Copy and Cut events, or the keys themselves, which is how a script or a
        // remote session sends them. Both in one frame do it once.
        let pressed = |i: &egui::InputState, which: Key| {
            i.events.iter().any(|e| matches!(e, egui::Event::Key { key, pressed: true, modifiers, .. } if *key == which && modifiers.command))
        };
        let (copy_key, cut_key) = ui.input(|i| {
            (
                i.events.iter().any(|e| matches!(e, egui::Event::Copy)) || pressed(i, Key::C),
                i.events.iter().any(|e| matches!(e, egui::Event::Cut)) || pressed(i, Key::X),
            )
        });
        let asked = ui.data_mut(|d| d.remove_temp::<u8>(ribbon_clip_id()));
        let (copy_key, cut_key) = (copy_key || asked == Some(1), cut_key || asked == Some(2));
        if copy_key || cut_key {
            // The heading that merely repeats the page's title is not content. It is the
            // title showing through, the title area is already drawing it, and the editor
            // hides it where it stands. Copying it carries a second copy of the title into
            // whatever box the words are pasted into, and that copy is not hidden, because
            // the rule that hides one only looks at the first block of the page. That is
            // the page with two titles the owner found.
            let whole = container::blocks_of(boxes, i);
            let range = if pageedit::is_title_echo(blocks, whole.start, shown_title) { whole.start + 1..whole.end } else { whole };
            let held = blocks.get(range).unwrap_or_default();
            let markdown = notecraft_formats::render::blocks_to_markdown(held);
            pageedit::remember_copied(&markdown, held);
            let html = notecraft_formats::render::blocks_to_html(held);
            let text = notecraft_formats::render::blocks_to_text(held);
            out.copy = Some((html, text));
            if cut_key {
                delete_at = Some(i);
            }
        }
    }
    // The selected box's menu from the keyboard (issue #380): Shift+F10 or the Menu key while a
    // box is selected opens it just inside the box's top corner, with the keyboard on its first row.
    if let (Some(_), None, Some(frame)) = (sel, menu_at, sel_frame)
        && caret.is_none()
        && floating::menu_keys_pressed(ui.ctx())
    {
        menu_at = Some(frame.min + vec2(8.0, 8.0));
        opened_now = true;
        floating::focus_first_row(ui.ctx(), menu_id());
    }
    // The selected container's menu, where the right click fell.
    let mut menu_rect: Option<Rect> = None;
    let mut menu_escaped = false;
    if let (Some(i), Some(at)) = (sel, menu_at) {
        let mut picked = false;
        let mut copy = false;
        let shown = floating::point_menu(ui.ctx(), menu_id(), Rect::from_pos(at), |menu| {
            floating::menu_heading(menu, crate::tl_id!("ui.this_box"), t);
            if floating::menu_row(menu, Some(Glyph::Mark(Mark::Cut)), crate::tl_id!("ui.cut"), t).clicked() {
                copy = true;
                delete_at = Some(i);
                picked = true;
            }
            if floating::menu_row(menu, Some(Glyph::Mark(Mark::Copy)), crate::tl_id!("ui.copy"), t).clicked() {
                copy = true;
                picked = true;
            }
            // The page's own entries stay reachable from here: a right click on a
            // box's words used to open the page's menu, and it still offers all of it.
            floating::menu_separator(menu, t);
            picked |= crate::pagemenu::items(menu, &mut out.acts, false, t);
            // Delete last, in a section of its own and in the warning colour (issue #380).
            floating::menu_separator(menu, t);
            if floating::menu_row_danger(menu, Some(Glyph::Mark(Mark::Delete)), crate::tl_id!("ui.delete"), t).clicked() {
                delete_at = Some(i);
                picked = true;
            }
        });
        if let Some(shown) = shown {
            menu_rect = Some(shown.response.rect);
            if copy {
                let held = blocks.get(container::blocks_of(boxes, i)).unwrap_or_default();
                let markdown = notecraft_formats::render::blocks_to_markdown(held);
                pageedit::remember_copied(&markdown, held);
                let html = notecraft_formats::render::blocks_to_html(held);
                let text = notecraft_formats::render::blocks_to_text(held);
                out.copy = Some((html, text));
            }
            let outside = ui.input(|i| i.pointer.any_click()) && !opened_now && !shown.response.rect.contains(pointer.unwrap_or_default());
            menu_escaped = ui.input(|i| i.key_pressed(Key::Escape));
            if picked || outside || menu_escaped {
                menu_at = None;
            }
        }
    }
    if let Some((block, kind)) = out.changed.select_object.take()
        && !in_background(boxes, block)
    {
        object_sel = Some((block, kind.clone()));
        *caret = None;
        out.changed.caret = true;
        ui.ctx().request_repaint();
        log::debug!("keyboard selected embedded object: block={block} kind={kind}");
    }

    // A press outside the selected container and its menu, or Escape, lets go of the selection.
    // So does the caret arriving in a container: the words are being edited, not the box.
    if sel.is_some() {
        // Ink picked up with the box is part of the selection: a press on it moves them, it does
        // not let go of them.
        let on_held_ink = |p: Pos2| crate::inkpad::held_area(ui.ctx()).is_some_and(|r| r.contains(p));
        let away = |p: Pos2| !sel_frame.is_some_and(|f| f.contains(p)) && !menu_rect.is_some_and(|m| m.contains(p)) && !on_held_ink(p);
        // Only a press on the page lets go of it: the ribbon's buttons act on the selected box, so a
        // press there must leave it selected.
        // A list the ribbon has opened over the page (the styles) is not the page either: a press on one of
        // its rows is a pick for the selected box.
        let over_a_popup = |p: Pos2| ui.ctx().layer_id_at(p).is_some_and(|l| l.order == egui::Order::Foreground);
        let pressed_away = ui.input(|i| i.pointer.primary_pressed())
            && !opened_now
            && pointer.is_some_and(|p| paper.rect.contains(p) && away(p) && !over_a_popup(p) && !scrollbar.is_some_and(|bar| bar.contains(p)));
        // Escape closes the box's menu first and leaves the box selected; a second Escape lets go.
        if pressed_away || caret.is_some() || (!menu_escaped && ui.input(|i| i.key_pressed(Key::Escape))) {
            sel = None;
            menu_at = None;
        }
    }
    // Escape with the picture's menu open closes the menu only; the picture stays selected, so
    // the keyboard is still on it (issue #380). A second Escape lets go of it.
    let picture_menu_open = crate::imagemenu::state(ui.ctx()).is_some();
    if object_sel.is_some() && (caret.is_some() || (!picture_menu_open && ui.input(|i| i.key_pressed(Key::Escape)))) {
        object_sel = None;
    }
    // With the picture's menu open the arrow keys belong to the menu's rows, not to moving off
    // the picture.
    if let Some(block) = object_sel.as_ref().filter(|_| !picture_menu_open).map(|(block, _)| *block) {
        let direction = ui.input(|i| {
            if i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::ArrowUp) {
                Some(false)
            } else if i.key_pressed(Key::ArrowDown) {
                Some(true)
            } else {
                None
            }
        });
        if let Some(down) = direction {
            let target = if down {
                pageedit::next_writable_block(blocks, block, shown_title)
            } else {
                pageedit::previous_writable_block(blocks, block, shown_title)
            };
            if let Some(target) = target {
                let text = pageedit::text_for_caret(blocks, target);
                *caret = Some(pageedit::Caret {
                    block: target,
                    text,
                    focus: true,
                    selection: (0, 0),
                    place: down.then_some(0),
                    cell: None,
                    span: None,
                    inline: None,
                });
                object_sel = None;
                out.changed.caret = true;
                log::debug!(
                    "keyboard moved from embedded object: image_block={block} direction={} caret_block={target}",
                    if down { "down" } else { "up" }
                );
            }
        } else if ui.input(|i| i.key_pressed(Key::ArrowRight)) {
            let target = pageedit::next_writable_block(blocks, block, shown_title);
            let target = target.or_else(|| {
                let at = block.saturating_add(1).min(blocks.len());
                blocks.insert(at, Block::Paragraph(Vec::new(), Vec::new()));
                out.changed.blocks = true;
                Some(at)
            });
            if let Some(target) = target {
                let text = pageedit::text_for_caret(blocks, target);
                *caret = Some(pageedit::Caret {
                    block: target,
                    text,
                    focus: true,
                    selection: (0, 0),
                    place: Some(0),
                    cell: None,
                    span: None,
                    inline: None,
                });
                object_sel = None;
                out.changed.caret = true;
                log::debug!("keyboard moved after embedded object: image_block={block} caret_block={target}");
            }
        }
    }
    if ctrl_clicking {
        *caret = caret_before.clone();
        object_sel = object_before.clone();
        let still_down = ui.input(|i| i.pointer.primary_down());
        ui.data_mut(|d| {
            if still_down {
                d.insert_temp(ctrl_click_id, true);
            } else {
                d.remove::<bool>(ctrl_click_id);
            }
        });
    }
    if let Some(at) = ctrl_toggle
        && !crate::inkpad::held_area(ui.ctx()).is_some_and(|r| r.contains(at))
    {
        let hit = frames.iter().position(|f| Rect::from_min_max(f.min - vec2(0.0, HANDLE * zoom), f.max).contains(at));
        let mut members: Vec<usize> = if group_before.is_empty() { sel_before.into_iter().collect() } else { group_before.clone() };
        if let Some(i) = hit {
            match members.iter().position(|m| *m == i) {
                Some(k) => {
                    members.remove(k);
                }
                None => members.push(i),
            }
            members.sort_unstable();
            if !members.is_empty() {
                object_sel = None;
            }
        }
        match members.as_slice() {
            [] => {
                sel = None;
                group.clear();
            }
            [one] => {
                sel = Some(*one);
                group.clear();
            }
            _ => {
                sel = None;
                group = members;
            }
        }
        out.changed.caret = true;
        log::debug!("SELECTION_CTRL_CLICK: at={at:?} box={hit:?} sel={sel:?} group={group:?}");
    }
    // Embedded objects have their own selection, separate from the containing box.
    // Both keys should remove the selected object, just as they remove selected text.
    if let Some((block, _)) = object_sel
        && caret.is_none()
        && !ui.ctx().egui_wants_keyboard_input()
        && ui.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace))
    {
        delete_object = Some(block);
        object_sel = None;
    }
    // Delete, from an object's language list (objectview.rs): the same as Delete on a picked one.
    if delete_object.is_none()
        && let Some(block) = ui.data_mut(|d| d.remove_temp::<usize>(delete_object_request_id()))
    {
        delete_object = Some(block);
        object_sel = None;
        *caret = None;
        // The box goes with its only block, so nothing in it stays selected: the next box would
        // take its place and be picked (CodeRabbit on #1343).
        if let Some((at, _)) = container::place(boxes, block)
            && boxes.get(at).is_some_and(|c| c.blocks <= 1)
        {
            sel = None;
            group.clear();
        }
    }
    ui.data_mut(|d| {
        if let Some((block, kind)) = object_sel {
            d.insert_temp(selected_object_id(), (block, kind.clone(), page_key.clone()));
            if kind == "image" {
                d.insert_temp(selected_image_id(), (block, page_key.clone()));
            } else {
                d.remove::<(usize, String)>(selected_image_id());
            }
        } else {
            d.remove::<(usize, String, String)>(selected_object_id());
            d.remove::<(usize, String)>(selected_image_id());
        }
    });

    // A block was added or taken away inside a container: it belongs to that one.
    let now = blocks.len();
    if now != before {
        let which = caret_box.unwrap_or(0).min(boxes.len().saturating_sub(1));
        log::debug!("BLOCK_COUNT: {before} -> {now} credited to box {which} (caret_box={caret_box:?})");
        if let Some(c) = boxes.get_mut(which) {
            let grew = now as i64 - before as i64;
            c.blocks = (c.blocks as i64 + grew).max(0) as usize;
        }
        out.boxes = true;
    }

    // A click in an empty box: give it a line to write in, and put the caret there.
    if let Some(i) = start_in
        && delete_at.is_none()
        && container::blocks_of(boxes, i).is_empty()
    {
        let at = container::blocks_of(boxes, i).start.min(blocks.len());
        log::debug!("FILL_EMPTY_BOX: i={i} inserts empty paragraph at block {at} (triggered by click)");
        blocks.insert(at, Block::Paragraph(Vec::new(), Vec::new()));
        // The blocks after it are one further down the page: what is kept against them follows.
        out.changed.columns |= cols.insert_block(at);
        out.justified |= justified.insert_block(at);
        if let Some(c) = boxes.get_mut(i) {
            c.blocks += 1;
        }
        *caret = Some(pageedit::Caret {
            block: at,
            text: String::new(),
            focus: true,
            selection: (0, 0),
            place: None,
            cell: None,
            span: None,
            inline: None,
        });
        out.changed.blocks = true;
        out.changed.caret = true;
        out.boxes = true;
        ui.ctx().request_repaint();
    }

    if let Some(i) = start_under_date
        && start_in.is_none()
        && delete_at.is_none()
        && container::blocks_of(boxes, i).len() == 1
    {
        let at = container::blocks_of(boxes, i).end.min(blocks.len());
        blocks.insert(at, Block::Paragraph(Vec::new(), Vec::new()));
        out.changed.columns |= cols.insert_block(at);
        out.justified |= justified.insert_block(at);
        if let Some(c) = boxes.get_mut(i) {
            c.blocks += 1;
        }
        *caret = Some(pageedit::Caret {
            block: at,
            text: String::new(),
            focus: true,
            selection: (0, 0),
            place: None,
            cell: None,
            span: None,
            inline: None,
        });
        out.changed.blocks = true;
        out.changed.caret = true;
        out.boxes = true;
        ui.ctx().request_repaint();
    }

    // Remove an embedded block after it has been drawn, so the current frame's
    // hit testing and selection affordance remain stable.
    if let Some(block) = delete_object
        && let Some((container_at, _)) = container::place(boxes, block)
        && block < blocks.len()
    {
        // What is kept for the blocks after it (table widths, justified lines) moves up with them.
        out.changed.columns |= cols.remove_blocks(block..block + 1);
        out.justified |= justified.remove_blocks(block..block + 1);
        // Check if this block is the only one in its container.
        if let Some(container) = boxes.get(container_at) {
            if container.blocks <= 1 {
                // Remove the whole container if it only has this one block.
                remove_container(blocks, boxes, container_at);
            } else {
                // Remove just this block; the container remains and owns the others.
                blocks.remove(block);
                // Update the container's block count.
                if let Some(c) = boxes.get_mut(container_at) {
                    c.blocks = c.blocks.saturating_sub(1);
                }
            }
        }
        out.changed.blocks = true;
        out.changed.caret = true;
        out.boxes = true;
        *caret = None;
        ui.ctx().request_repaint();
    }

    // One keyboard deletion per selection. Menu actions such as Cut still target their
    // explicit container, not a group that did not supply the clipboard contents.
    let delete_selection = delete_object.is_none()
        && caret.is_none()
        && !ui.ctx().egui_wants_keyboard_input()
        && ui.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace));
    let mut deleting: Vec<usize> = if let Some(i) = delete_at {
        vec![i]
    } else if delete_selection && !group.is_empty() {
        group.clone()
    } else if delete_selection {
        sel.into_iter().collect()
    } else {
        Vec::new()
    };
    deleting.sort_unstable();
    deleting.dedup();
    let mut deleted_selection = false;
    for &i in deleting.iter().rev() {
        let gone = container::blocks_of(boxes, i);
        if remove_container(blocks, boxes, i) {
            out.changed.columns |= cols.remove_blocks(gone.clone());
            out.justified |= justified.remove_blocks(gone);
            deleted_selection = true;
        }
    }
    if deleted_selection {
        out.changed.blocks = true;
        out.changed.caret = true;
        out.boxes = true;
        *caret = None;
        sel = None;
        group.clear();
        group_shift = None;
        menu_at = None;
        ui.ctx().request_repaint();
    }
    // A menu belongs to a selection: with none, there is no menu.
    if sel.is_none() {
        menu_at = None;
    }
    // Remember where words are selected, but only while no button is down: a press moves the
    // selection, and what is wanted is how it stood before.
    if !ui.input(|i| i.pointer.any_down()) {
        let words = caret
            .as_ref()
            .filter(|c| c.selection.0 != c.selection.1)
            .and_then(|c| container::place(boxes, c.block).map(|(i, _)| (i, c.block, c.selection.0, c.selection.1)));
        ui.data_mut(|d| match words {
            Some(w) => {
                d.insert_temp(words_id(), w);
            }
            None => {
                d.remove::<(usize, usize, usize, usize)>(words_id());
            }
        });
    }
    ui.data_mut(|d| {
        match sel {
            Some(i) => {
                d.insert_temp(selected_id(), (i, page_key.clone()));
            }
            None => {
                d.remove::<(usize, String)>(selected_id());
            }
        }
        match menu_at {
            Some(p) => {
                d.insert_temp(menu_id(), p);
            }
            None => d.remove::<Pos2>(menu_id()),
        }
    });

    // The containers were drawn in child uis, which do not move this ui's cursor. Claim the
    // space they took, so the page scrolls to their bottom and so the room under them really
    // is under them: allocated at the cursor it would sit on top of the first container and
    // take every click meant for a block.
    ui.allocate_rect(Rect::from_min_max(area.min, pos2(area.max.x, bottom)), Sense::hover());
    // Open paper beside or between the boxes: a click there starts a box of its own where the pointer
    // is, as it does under them. It does nothing when it only lets go of a selected box or a menu,
    // or when it landed in a box's own margin.
    if paper.clicked()
        && !paper_click_only_dismisses
        && let Some(at) = paper.interact_pointer_pos()
        && at.y < bottom
        && !frames.iter().any(|f| f.expand(3.0).contains(at))
    {
        let where_ = paper_spot(at, area, zoom);
        start_a_box(blocks, boxes, caret, where_, paper_room(area, zoom));
        out.changed.caret = true;
        out.changed.blocks = true;
        out.boxes = true;
        ui.ctx().request_repaint();
    }
    if paper.hovered() && at_open_paper(ui, &frames) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
    }
    // Bare page: a click starts a box of its own where the pointer is, which is how
    // OneNote treats a click on open paper - the words begin where you pointed, not at
    // the end of whatever was written last.
    let rest = (area.max.y - bottom).max(40.0);
    let under = Rect::from_min_size(pos2(area.min.x, bottom), vec2(area.width(), rest.max(260.0)));
    // The room under the boxes is allocated at the page's width, so the page scrolls as it did,
    // and takes clicks from there to the canvas's right edge.
    ui.allocate_rect(under, Sense::hover());
    // The click target goes on down to the bottom of the window as well (#796): `area` is about one
    // view tall from the top of the page, so on a page that ink has made longer, scrolled down to
    // its new bottom, the room under the boxes ended above the view and a click there did nothing.
    // Only the target grows; the room allocated stays as it was, so the page does not grow with it.
    let below_bottom = under.max.y.max(open_bottom);
    let below = ui.interact(Rect::from_min_max(under.min, pos2(open_right, below_bottom)), ui.id().with("open-paper-below"), Sense::click());
    if below.clicked() && !paper_click_only_dismisses {
        out.changed.caret = true;
        match below.interact_pointer_pos() {
            Some(at) => {
                let where_ = paper_spot(at, area, zoom);
                start_a_box(blocks, boxes, caret, where_, paper_room(area, zoom));
                out.boxes = true;
                out.changed.blocks = true;
            }
            None => {
                pageedit::click_below(blocks, caret);
            }
        }
    }
    if below.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
    }
    // The caret left a box this frame, for another box, new paper, a picture or Escape. If
    // nothing was written in the box it left, the box goes. Not when a box was deleted this
    // frame, which renumbers the boxes, and not when the box left is the selected one: a box
    // picked by its handle is about to be moved, and the caret leaves it to let that happen.
    let caret_now = caret.as_ref().and_then(|c| container::place(boxes, c.block)).map(|(i, _)| i);
    if let Some(left) = caret_box
        && caret_now != Some(left)
        && !deleted_selection
        && delete_object.is_none()
        && sel != Some(left)
        && !group.contains(&left)
        && let Some(gone) = drop_if_blank(blocks, boxes, caret, left)
    {
        // What was remembered this frame by box or block number moves up past the box that went.
        let n = gone.len();
        sel = sel.and_then(|i| index_after_removal(i, left));
        group = group.into_iter().filter_map(|i| index_after_removal(i, left)).collect();
        group_shift = group_shift.and_then(|(i, dx, dy)| index_after_removal(i, left).map(|i| (i, dx, dy)));
        ui.data_mut(|d| {
            if let Some((k, on)) = d.get_temp::<(usize, String)>(selected_id())
                && k > left
            {
                d.insert_temp(selected_id(), (k - 1, on));
            }
            if let Some((b, kind, on)) = d.get_temp::<(usize, String, String)>(selected_object_id())
                && b >= gone.end
            {
                d.insert_temp(selected_object_id(), (b - n, kind, on));
            }
            if let Some((b, on)) = d.get_temp::<(usize, String)>(selected_image_id())
                && b >= gone.end
            {
                d.insert_temp(selected_image_id(), (b - n, on));
            }
            // Measured again on the next frame with no button down.
            d.remove::<(usize, usize, usize, usize)>(words_id());
        });
        out.changed.columns |= cols.remove_blocks(gone.clone());
        out.justified |= justified.remove_blocks(gone);
        out.changed.blocks = true;
        out.changed.caret = true;
        out.boxes = true;
        ui.ctx().request_repaint();
    }

    // The boxes of a group move together: one was dragged by its strip, the others follow it.
    if let Some((moved, dx, dy)) = group_shift {
        for &j in group.iter().filter(|j| **j != moved) {
            if let Some(c) = boxes.get_mut(j) {
                *c = c.at(c.x + dx, c.y + dy);
            }
        }
        out.boxes = true;
    }
    // A group is let go like a single box: Escape, the caret going into words, or a press on the
    // page away from it.
    if !group.is_empty() {
        let pressed_away = ui.input(|i| i.pointer.primary_pressed())
            && pointer.is_some_and(|p| area.contains(p) || paper.rect.contains(p) || below.rect.contains(p))
            && !pointer.is_some_and(|p| group_frames.iter().any(|f| f.contains(p)))
            && !pointer.is_some_and(|p| crate::inkpad::held_area(ui.ctx()).is_some_and(|r| r.contains(p)));
        if pressed_away || caret.is_some() || ui.input(|i| i.key_pressed(Key::Escape)) {
            group.clear();
        }
    }

    // The selection box, as in OneNote: a press on open paper and a drag draw it, from where the
    // press was to the pointer. Let go, every box it touches is selected. It is followed from the
    // pointer rather than by the paper sensing drags: the paper lies under the boxes, and sensing
    // drags it would take them from the words and cells in the boxes.
    let to_page = |p: Pos2| ((p.x - area.min.x) / zoom.max(0.01), (p.y - area.min.y) / zoom.max(0.01));
    let to_screen = |(x, y): (f32, f32)| pos2(area.min.x + x * zoom, area.min.y + y * zoom);
    let pressed_at = ui.input(|i| if i.pointer.primary_pressed() { i.pointer.press_origin() } else { None });
    if let Some(from) = pressed_at
        && (paper.hovered() || below.hovered())
        && !frames.iter().any(|f| f.expand(3.0).contains(from))
    {
        ui.data_mut(|d| d.insert_temp(selection_box_id(), (to_page(from), page_key.clone())));
        out.selection_started = true;
    }
    let started = ui.data(|d| d.get_temp::<((f32, f32), String)>(selection_box_id())).filter(|(_, on)| *on == page_key).map(|(at, _)| at);
    if let Some(from) = started {
        let down = ui.input(|i| i.pointer.primary_down());
        let from_screen = to_screen(from);
        // A click is a click: only a drag past a few points is a selection box.
        if let Some(now) = pointer.filter(|now| (*now - from_screen).length() > 6.0) {
            let shown = Rect::from_two_pos(from_screen, now);
            if down {
                if !group.is_empty() || sel.is_some() {
                    group.clear();
                    sel = None;
                    // Already put away for the next frame above: a new selection box lets go of them.
                    ui.data_mut(|d| {
                        d.remove::<(usize, String)>(selected_id());
                        d.remove::<Pos2>(menu_id());
                    });
                }
                ui.painter().rect_filled(shown, 0.0, t.accent.gamma_multiply(0.12));
                ui.painter().rect_stroke(shown, 0.0, egui::Stroke::new(1.0, t.accent), egui::StrokeKind::Inside);
                // What it would take if let go now is shown, so it can be aimed: the boxes are
                // shaded here, and the ink layer outlines the writing ([`selection_preview`]).
                for (i, f) in frames.iter().enumerate() {
                    let range = container::blocks_of(boxes, i);
                    let something = blocks.get(range).is_some_and(|held| held.iter().any(crate::preview::keeps_its_box));
                    if something && f.intersects(shown) {
                        ui.painter().rect_filled(*f, 3.0, t.accent.gamma_multiply(0.10));
                        ui.painter().rect_stroke(*f, 3.0 * zoom, egui::Stroke::new(1.0, t.accent), egui::StrokeKind::Inside);
                    }
                }
                ui.data_mut(|d| d.insert_temp(selection_preview_id(), shown));
                ui.ctx().request_repaint();
            } else {
                // A box with nothing in it has nothing to select: it is only where a cursor was put.
                let holds_something = |i: usize| {
                    let range = container::blocks_of(boxes, i);
                    blocks.get(range).is_some_and(|held| held.iter().any(crate::preview::keeps_its_box))
                };
                let picked: Vec<usize> =
                    frames.iter().enumerate().filter(|(i, f)| f.intersects(shown) && holds_something(*i)).map(|(i, _)| i).collect();
                log::debug!("SELECTION_BOX: rect={shown:?} picked={picked:?}");
                out.selection_box = Some(shown);
                match picked.as_slice() {
                    [] => {}
                    [one] => sel = Some(*one),
                    _ => group = picked.clone(),
                }
                if !picked.is_empty() {
                    *caret = None;
                    out.changed.caret = true;
                }
            }
        }
        if !down {
            ui.data_mut(|d| d.remove::<((f32, f32), String)>(selection_box_id()));
        }
    }
    if started.is_none() || !ui.input(|i| i.pointer.primary_down()) {
        ui.data_mut(|d| d.remove::<Rect>(selection_preview_id()));
    }
    ui.data_mut(|d| {
        if group.len() > 1 {
            d.insert_temp(group_id(), (group.clone(), page_key.clone()));
        } else {
            d.remove::<(Vec<usize>, String)>(group_id());
        }
        if let Some(i) = sel {
            d.insert_temp(selected_id(), (i, page_key.clone()));
        }
    });
    out.bottom = page_points_below(area, filled_bottom, zoom);
    out.frames = page_frames(area, boxes, &frames, zoom);
    out.right = page_points_right(area, right, zoom);
    ui.data_mut(|d| d.insert_temp(edges_id(), edges));
    out
}

/// Draws the arranged page without registering text or container editing responses.
/// Drawing and ink-selection tools own pointer input for the whole page; painting the
/// ordinary text editors underneath them would still let egui update text selection.
#[allow(clippy::too_many_arguments)]
pub fn show_ink_view(
    ui: &mut Ui,
    blocks: &[Block],
    boxes: &mut Vec<Container>,
    page_dir: &std::path::Path,
    t: &Tokens,
    page: Option<notecraft_model::Dir>,
    justified: &notecraft_model::justify::Justified,
    // The page's table layout, so a table keeps its widths, borders, shading and alignment
    // while a pen is in hand (issue #263).
    columns: &notecraft_model::tablecols::Widths,
    shown_title: &str,
    zoom: f32,
    touch_tap: Option<egui::Pos2>,
) -> Moved {
    if !page.is_some_and(notecraft_model::Dir::is_rtl) {
        return show_ink_placed(ui, blocks, boxes, page_dir, t, page, justified, columns, shown_title, zoom, touch_tap);
    }
    // The same places as the page shows while it is written in: see [`mirror`].
    let room = room(ui, zoom);
    mirror(boxes, room);
    let mut out = show_ink_placed(ui, blocks, boxes, page_dir, t, page, justified, columns, shown_title, zoom, touch_tap);
    mirror(boxes, room);
    mirror_report(&mut out, room);
    out
}

#[allow(clippy::too_many_arguments)]
fn show_ink_placed(
    ui: &mut Ui,
    blocks: &[Block],
    boxes: &mut Vec<Container>,
    page_dir: &std::path::Path,
    t: &Tokens,
    page: Option<notecraft_model::Dir>,
    justified: &notecraft_model::justify::Justified,
    columns: &notecraft_model::tablecols::Widths,
    shown_title: &str,
    zoom: f32,
    touch_tap: Option<egui::Pos2>,
) -> Moved {
    let mut out = Moved::default();
    // What was drawn last frame is let go, as the ordinary view does: kept, the list of pictures
    // drawn grew by every picture on the page each frame the pen was in hand, and each picture
    // drawn went through all of it, so the page grew slower the longer the pen was held.
    ui.data_mut(|d| {
        d.remove::<Vec<crate::preview::RenderedImage>>(crate::preview::rendered_images_id());
        d.remove::<Vec<(usize, Rect, String)>>(crate::preview::object_hits_id());
        d.remove::<Vec<(usize, f32)>>(pageedit::after_picture_tops_id());
        d.remove::<Vec<(usize, f32, f32, f32)>>(pageedit::block_tops_id());
    });
    let area = ui.available_rect_before_wrap();
    out.origin = area.min;
    *boxes = container::fit(boxes, blocks.len(), (area.width() / zoom - 2.0 * PAD).max(container::MIN_WIDTH));
    let mut bottom = area.min.y;
    let mut right = area.min.x;
    let mut ink_frames: Vec<Rect> = Vec::with_capacity(boxes.len());

    let backgrounds = paint_background_boxes(ui, area, blocks, boxes, page_dir, t, page, zoom);
    for (container_index, container) in boxes.iter().copied().enumerate() {
        if let Some(frame) = backgrounds[container_index] {
            bottom = bottom.max(frame.max.y);
            right = right.max(frame.max.x);
            ink_frames.push(Rect::NOTHING);
            continue;
        }
        let range = container::blocks_of(boxes, container_index);
        let inner = Rect::from_min_size(
            pos2(area.min.x + container.x * zoom + PAD * zoom, area.min.y + container.y * zoom + HANDLE * zoom),
            vec2(container.width * zoom, area.height()),
        );
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(*ui.layout()));
        child.set_width(container.width * zoom);
        // Spaced as the ordinary view spaces them, at every zoom (see `show`).
        child.spacing_mut().item_spacing.y *= zoom;
        let child_id = child.id();
        let first = range.start;
        // The box's first block keeps its header, as the editor draws it above the box: the row is
        // reserved the same way here, so the pen view and the page lay the blocks out alike.
        let box_first = range.clone().find(|&n| blocks.get(n).is_some() && !pageedit::is_title_echo(blocks, n, shown_title));
        for index in range {
            if pageedit::is_title_echo(blocks, index, shown_title) {
                continue;
            }
            let Some(block) = blocks.get(index) else { continue };
            crate::preview::make_room(&mut child, justified, index, first, zoom);
            // The block header belongs to the box's frame: only the box's first block draws one, above
            // the frame, whatever the block is (a table included). Block content draws none (see `pageedit`).
            if box_first == Some(index) {
                let _ = crate::block_emoji::header(&mut child, page_dir, index, block.emoji(), false, zoom);
            }
            if matches!(block, Block::Table { .. }) {
                pageedit::show_table_read(&mut child, block, index, t, page, columns, zoom);
                continue;
            }
            // In a scope of its own, as the ordinary view draws a finished block: egui spaces a
            // scope from the next block as it spaces the block itself, and drawn straight into
            // the column the blocks sat a little closer, so the page jumped when the pen was
            // picked up or put down.
            let mixed = pageedit::mixed_text_spans(block);
            let shown = child.scope(|ui| {
                crate::preview::show_ink_block(
                    ui,
                    block,
                    index,
                    page_dir,
                    t,
                    page,
                    justified.mark_of(index),
                    child_id.with(("ink-view-block", index)),
                    zoom,
                    touch_tap.filter(|_| mixed.is_some()),
                )
            });
            let text_rect = if mixed.is_some() {
                shown.inner.words.as_ref().map(|words| words.bounds)
            } else if pageedit::is_writable(block) && !crate::preview::is_blank(block) && crate::preview::object_kind(block).is_none() {
                Some(shown.response.rect)
            } else {
                None
            };
            if let Some(rect) = text_rect {
                let target = rect.intersect(child.clip_rect());
                if target.is_positive() {
                    out.touch_targets.push(target);
                    if let Some(at) = touch_tap.filter(|&at| target.contains(at)) {
                        let _floor = crate::preview::hold_floor(justified, index, zoom);
                        let character = if let Some(spans) = mixed {
                            shown.inner.words.as_ref().and_then(|words| words.character).map_or_else(
                                || pageedit::mixed_text_char_under(&child, block, spans, rect, at, t, page, zoom),
                                |drawn| pageedit::mixed_text_edit_offset(spans, drawn),
                            )
                        } else {
                            pageedit::char_under(&child, block, &shown.inner.response, at, t, page, zoom)
                        };
                        out.touch_caret = Some((index, character));
                    }
                }
            }
        }
        let used = child.min_rect().height().max(18.0);
        bottom = bottom.max(area.min.y + container.y * zoom + HANDLE * zoom + used + PAD * zoom);
        right = right.max(child.min_rect().max.x.max(inner.max.x) + PAD * zoom);
        ink_frames.push(Rect::from_min_max(
            pos2(inner.min.x - PAD * zoom, inner.min.y),
            pos2(child.min_rect().max.x.max(inner.max.x) + PAD * zoom, inner.min.y + used + PAD * zoom),
        ));
    }

    // Child UIs do not advance the parent cursor; reserve their complete page-space extent
    // so scrolling and the following ink-layer allocation match the editable page.
    ui.allocate_rect(Rect::from_min_max(area.min, pos2(area.max.x, bottom)), Sense::hover());
    out.bottom = page_points_below(area, bottom, zoom);
    out.right = page_points_right(area, right, zoom);
    out.frames = page_frames(area, boxes, &ink_frames, zoom);
    out
}

/// The boxes' frames as drawn on screen, back in page points from the page's top left, each
/// starting at its box's own corner so the move handle above the frame is counted in.
/// What a box with a colour or paper of its own draws behind its words, inside its frame: the
/// colour washed into the theme the way a page's named colour is (an exact one as it is), then
/// the paper's lines in the theme's rule colours.
fn box_backdrop(t: &Tokens, b: &Container, frame: Rect, zoom: f32) -> Vec<egui::Shape> {
    let mut shapes = Vec::new();
    if let Some(colour) = b.colour {
        let fill = match colour {
            notecraft_model::container::BoxColour::Named(named) => {
                let (r, g, bl) = named.rgb(t.editor.r() < 128);
                crate::theme::mix(t.editor, egui::Color32::from_rgb(r, g, bl), 0.16)
            }
            notecraft_model::container::BoxColour::Exact([r, g, bl]) => egui::Color32::from_rgb(r, g, bl),
        };
        shapes.push(egui::Shape::rect_filled(frame, 3.0 * zoom, fill));
    }
    if let Some(rules) = b.paper.and_then(crate::ribbon::RuleLines::parse) {
        let (line, strong) = crate::theme::rule_lines_in(t, None);
        let area = frame.shrink(1.0);
        shapes.extend(crate::ribbon::paper_shapes(area, rules, zoom, area.min, line, strong));
    }
    shapes
}

fn page_frames(area: Rect, boxes: &[Container], frames: &[Rect], zoom: f32) -> Vec<Rect> {
    let z = zoom.max(0.01);
    boxes
        .iter()
        .zip(frames)
        .map(|(b, f)| Rect::from_min_max(pos2(b.x, b.y), pos2(((f.max.x - area.min.x) / z).max(b.x), ((f.max.y - area.min.y) / z).max(b.y))))
        .collect()
}

/// How far down the page the boxes reach, in page points, from `bottom` on screen: what
/// [`Moved::bottom`] reports, so a box added later (a printout) can be placed under them.
fn page_points_below(area: Rect, bottom: f32, zoom: f32) -> f32 {
    if zoom > 0.0 { ((bottom - area.min.y) / zoom).max(0.0) } else { 0.0 }
}

/// How far right the boxes reach, in page points, from `right` on screen: [`Moved::right`].
fn page_points_right(area: Rect, right: f32, zoom: f32) -> f32 {
    if zoom > 0.0 { ((right - area.min.x) / zoom).max(0.0) } else { 0.0 }
}

/// The list of blocks that are pictures of background boxes, kept for the picture menu's check mark.
pub fn background_blocks_id() -> egui::Id {
    egui::Id::new("background-picture-blocks")
}

fn in_background(boxes: &[Container], block: usize) -> bool {
    container::place(boxes, block).is_some_and(|(index, _)| boxes[index].background)
}

/// The image or first printout page to name a pinned box. A box with unrelated
/// content remains visible in the ordinary layer if its file was edited externally.
fn background_picture(blocks: &[Block], range: &std::ops::Range<usize>) -> Option<usize> {
    if range.len() == 1 {
        return matches!(blocks.get(range.start), Some(Block::Image { .. })).then_some(range.start);
    }
    let first = range.clone().find(|&i| blocks.get(i).and_then(printout_source).is_some())?;
    (printout_blocks(blocks, range, first).as_ref() == Some(range)).then_some(first)
}

/// Each background can be made editable from the page menu without hitting its picture.
pub(crate) fn background_menu_items<'a>(blocks: &'a [Block], boxes: &[Container]) -> Vec<(usize, &'a str)> {
    boxes
        .iter()
        .enumerate()
        .filter(|(_, b)| b.background)
        .filter_map(|(index, _)| {
            let block = background_picture(blocks, &container::blocks_of(boxes, index))?;
            let Block::Image { src, alt, .. } = blocks.get(block)? else { return None };
            let name = match crate::picture_text::printout_source(src) {
                Some(file) => file.rsplit('/').next().unwrap_or(file),
                None if !alt.is_empty() => alt,
                None => src.rsplit('/').next().unwrap_or(src),
            };
            Some((block, name))
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn paint_background_boxes(
    ui: &mut Ui,
    area: Rect,
    blocks: &[Block],
    boxes: &[Container],
    page_dir: &std::path::Path,
    t: &Tokens,
    page: Option<notecraft_model::Dir>,
    zoom: f32,
) -> Vec<Option<Rect>> {
    let mut frames = vec![None; boxes.len()];
    let mut pictures = Vec::new();
    let fit_date = page_prefs(ui).fit_date_box;
    for (index, b) in boxes.iter().enumerate().filter(|(_, b)| b.background) {
        let range = container::blocks_of(boxes, index);
        if background_picture(blocks, &range).is_none() {
            continue;
        }
        let pad = PAD * zoom;
        let at = area.min + vec2(b.x * zoom, (b.y + crate::block_emoji::HEADER_ROW + HANDLE) * zoom);
        let inner = Rect::from_min_size(at + vec2(pad, 0.0), vec2(b.width * zoom, area.height()));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(*ui.layout()));
        child.set_width(b.width * zoom);
        child.spacing_mut().item_spacing.y *= zoom;
        for block in range.clone() {
            let Some(content) = blocks.get(block) else { continue };
            if matches!(content, Block::Image { .. }) {
                pictures.push(block);
            }
            child.scope(|ui| crate::preview::paint_background_block(ui, content, block, page_dir, t, page, zoom));
        }
        let used = container_content_height(blocks, &range, child.min_rect().height().max(18.0), zoom, fit_date);
        let width = child.min_rect().width().max(b.width * zoom);
        frames[index] = Some(Rect::from_min_size(at, vec2(width + 2.0 * pad, used + pad)));
    }
    ui.data_mut(|d| d.insert_temp(background_blocks_id(), pictures));
    frames
}

fn block_has_image(block: &Block) -> bool {
    match block {
        Block::Image { .. } => true,
        Block::Paragraph(spans, _) => spans.iter().any(|span| span.image.is_some()),
        _ => false,
    }
}

fn image_can_resize(kind: &str) -> bool {
    kind == "image"
}

/// A diagram or an equation is shown as its drawing: a click picks it, as a picture is picked,
/// and a double-click or the switch in its header opens its source (objectview.rs).
/// Where an object's language list asks for its block to be taken out of the page.
pub(crate) fn delete_object_request_id() -> egui::Id {
    egui::Id::new("delete-object-request")
}

fn source_on_double_click(kind: &str) -> bool {
    matches!(kind, "diagram" | "math")
}

/// Keep a date-only new page usable without serializing empty paragraphs into the file.
/// The height a box is drawn, on screen, from the height `used` by what is in it (on screen too).
/// The lines it adds are lines of the page, so they follow the `zoom` like the words.
/// How tall a box's inside is: what its blocks take and a line to write on. A new page's date box,
/// holding only the date, is given twenty empty lines below it unless `fit_date` (File > Options:
/// Fit the date box), when it fits its date like any other box.
fn container_content_height(blocks: &[Block], range: &std::ops::Range<usize>, used: f32, zoom: f32, fit_date: bool) -> f32 {
    let date_only = range.len() == 1 && pageedit::is_page_stamp(blocks, range.start);
    let minimum = if date_only && !fit_date { INITIAL_PAGE_LINES * EMPTY_LINE_HEIGHT } else { 0.0 };
    used.max(minimum * zoom) + TRAILING_LINE_HEIGHT * zoom
}

fn resize_handle_rects(rect: Rect) -> [Rect; 8] {
    // The visible edge resizes between the corner handles. Cap the target thickness on tiny
    // pictures so they still have a body that can be dragged.
    let corner = (rect.size() * 0.5).min(vec2(IMAGE_HANDLE_TARGET, IMAGE_HANDLE_TARGET));
    let horizontal = vec2(rect.width() - corner.x, corner.y);
    let vertical = vec2(corner.x, rect.height() - corner.y);
    [
        (rect.left_top(), corner),
        (rect.center_top(), horizontal),
        (rect.right_top(), corner),
        (rect.left_center(), vertical),
        (rect.right_center(), vertical),
        (rect.left_bottom(), corner),
        (rect.center_bottom(), horizontal),
        (rect.right_bottom(), corner),
    ]
    .map(|(point, size)| Rect::from_center_size(point, size))
}

fn image_resize_id(ui: &Ui, page: &std::path::Path, block: usize, handle: usize) -> Id {
    ui.id().with(("image-resize", page, block, handle))
}

fn resize_picture(
    ui: &Ui,
    page: &std::path::Path,
    block: usize,
    rect: Rect,
    picture: &mut Block,
    container: &mut Container,
    zoom: f32,
    t: &Tokens,
) -> bool {
    let Block::Image { width, height, .. } = picture else { return false };
    let primary = egui::PointerButton::Primary;
    let (pressed, released, press_at, cancelled, shift) = ui.input(|input| {
        (
            input.pointer.primary_pressed(),
            input.pointer.primary_released(),
            input.pointer.press_origin(),
            input.key_pressed(Key::Escape),
            input.modifiers.shift,
        )
    });
    let mark_size = (6.0 * zoom).clamp(5.0, 9.0);
    let stroke = egui::Stroke::new(1.0, t.accent);
    let mut changed = false;
    for (index, target) in resize_handle_rects(rect).into_iter().enumerate() {
        let id = image_resize_id(ui, page, block, index);
        // Capture the click as well as the drag without adding a Tab stop. A click on a
        // resize handle must not place a caret in the text beneath the handle.
        let handle = ui.interact(target, id, Sense::CLICK | Sense::DRAG);
        let dragging = handle.dragged_by(primary);
        if handle.hovered() || dragging {
            let cursor = match index {
                0 | 7 => egui::CursorIcon::ResizeNwSe,
                2 | 5 => egui::CursorIcon::ResizeNeSw,
                1 | 6 => egui::CursorIcon::ResizeVertical,
                _ => egui::CursorIcon::ResizeHorizontal,
            };
            ui.ctx().set_cursor_icon(cursor);
        }
        let start_id = id.with("start");
        if (pressed && handle.is_pointer_button_down_on()
            || handle.drag_started_by(primary) && ui.data(|data| data.get_temp::<ImageResizeStart>(start_id)).is_none())
            && let Some(pointer) = press_at.or_else(|| handle.interact_pointer_pos())
        {
            // The press was on the displayed edge. Size from that edge, including when
            // the natural image is fitted to the page and has no stored dimensions yet.
            let start = ImageResizeStart { x: container.x, y: container.y, width: rect.width() / zoom, height: rect.height() / zoom, pointer };
            ui.data_mut(|data| data.insert_temp(start_id, start));
        }
        if !cancelled
            && (dragging || released)
            && let Some(start) = ui.data(|data| data.get_temp::<ImageResizeStart>(start_id))
            && let Some(pointer) = handle.interact_pointer_pos().or_else(|| ui.ctx().pointer_latest_pos())
        {
            // The release frame can deliver one final pointer movement. Keep the original
            // press and geometry until that movement has been applied.
            let delta = (pointer - start.pointer) / zoom;
            let geometry = resize_image(start.width, start.height, delta, index, shift);
            if (delta != egui::Vec2::ZERO || dragging || handle.drag_stopped_by(primary))
                && (*width != Some(geometry.width) || *height != Some(geometry.height))
            {
                if container.blocks == 1 {
                    container.x = start.x + geometry.offset.x;
                    container.y = start.y + geometry.offset.y;
                    container.width = geometry.width;
                } else {
                    // A picture in a shared box keeps the surrounding text in place.
                    container.width = container.width.max(geometry.width);
                }
                *width = Some(geometry.width);
                *height = Some(geometry.height);
                changed = true;
            }
        }
        if handle.drag_stopped() || released || cancelled {
            ui.data_mut(|data| data.remove::<ImageResizeStart>(start_id));
        }
        let mark = Rect::from_center_size(target.center(), target.size().min(vec2(mark_size, mark_size)));
        let fill = if dragging {
            t.accent
        } else if handle.hovered() {
            t.row_hover
        } else {
            t.editor
        };
        ui.painter().rect_filled(mark, 1.0, fill);
        ui.painter().rect_stroke(mark, 1.0, stroke, egui::StrokeKind::Inside);
    }
    changed
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ImageResize {
    offset: egui::Vec2,
    width: f32,
    height: f32,
}

#[derive(Clone, Copy, Debug)]
struct ImageResizeStart {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    pointer: egui::Pos2,
}

fn resize_image(width: f32, height: f32, delta: egui::Vec2, handle: usize, shift: bool) -> ImageResize {
    const MIN: f32 = 16.0;
    let aspect = (width / height).max(f32::EPSILON);
    let corner = matches!(handle, 0 | 2 | 5 | 7);
    let preserve_aspect = corner && !shift;
    let mut new_width = width;
    let mut new_height = height;

    match handle {
        0 | 3 | 5 => new_width = width - delta.x,
        2 | 4 | 7 => new_width = width + delta.x,
        _ => {}
    }
    match handle {
        0..=2 => new_height = height - delta.y,
        5..=7 => new_height = height + delta.y,
        _ => {}
    }

    if preserve_aspect {
        // Both axes ask for a width change: the horizontal one directly, the vertical one through
        // the aspect ratio. Blend them, each weighted by its own size, rather than picking the
        // larger: picking flips from one axis to the other in a single frame where the two are
        // about equal and opposite (a corner dragged across the picture's other diagonal), and
        // the picture jumped between a smaller and a larger size. The blend moves smoothly through
        // that point, and still gives a single-axis drag or a drag along the diagonal in full.
        let horizontal = new_width - width;
        let vertical = (new_height - height) * aspect;
        let weight = horizontal.abs() + vertical.abs();
        let signed = if weight > f32::EPSILON { (horizontal * horizontal.abs() + vertical * vertical.abs()) / weight } else { 0.0 };
        new_width = (width + signed).max(MIN.max(MIN * aspect));
        new_height = new_width / aspect;
    } else {
        if matches!(handle, 0 | 2..=5 | 7) {
            new_width = new_width.max(MIN);
        }
        if matches!(handle, 0..=2 | 5..=7) {
            new_height = new_height.max(MIN);
        }
    }

    // Use the size that actually fits after clamping so the far edge cannot drift.
    let offset =
        vec2(if matches!(handle, 0 | 3 | 5) { width - new_width } else { 0.0 }, if matches!(handle, 0..=2) { height - new_height } else { 0.0 });
    ImageResize { offset, width: new_width, height: new_height }
}

/// Where a dragged point goes this frame, in page points: `at` moved by `delta`, or, with a grid
/// `snap` step, the grid line nearest where the pointer has taken it. The pointer's own,
/// unsnapped place is kept under `id` for the length of the drag, so the box steps from line to
/// line as the pointer goes rather than sticking: a frame's movement is usually far less than a
/// step, and rounding it each frame would throw it away. Without a grid the point just follows
/// the pointer, as it always has.
fn dragged_to(ui: &Ui, id: egui::Id, at: (f32, f32), delta: egui::Vec2, started: bool, snap: Option<f32>) -> (f32, f32) {
    let Some(step) = snap else {
        ui.data_mut(|d| d.remove::<(f32, f32)>(id));
        return (at.0 + delta.x, at.1 + delta.y);
    };
    let free = if started { None } else { ui.data(|d| d.get_temp::<(f32, f32)>(id)) };
    let free = free.unwrap_or(at);
    let free = (free.0 + delta.x, free.1 + delta.y);
    ui.data_mut(|d| d.insert_temp(id, free));
    (to_grid(free.0, step), to_grid(free.1, step))
}

fn box_drag_id() -> egui::Id {
    egui::Id::new("container-drag-scrolls")
}

/// Whether a box, a picture or another object is being moved this pass, scrolling the page at its
/// edges itself; a drag that selects words then leaves the scrolling to it (issue #1028).
pub(crate) fn box_drag_this_pass(ctx: &egui::Context) -> bool {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<u64>(box_drag_id())) == Some(pass)
}

/// While a box is dragged with the pointer near the top or bottom of the view, scrolls the page
/// that way, faster the nearer the edge the pointer is, so a box can be taken further than the
/// window shows. Gives how far the box moves on the page with the scroll, in page points, so it
/// stays under the pointer. The page does not scroll up past its own top (`page_top`, on screen).
fn scroll_at_edges(ui: &Ui, page_top: f32, zoom: f32) -> f32 {
    /// How near the edge, in points, the pointer starts the page scrolling.
    const BAND: f32 = 48.0;
    let pass = ui.ctx().cumulative_pass_nr();
    ui.ctx().data_mut(|d| d.insert_temp(box_drag_id(), pass));
    /// Points a second, with the pointer at the edge or past it.
    const FASTEST: f32 = 1200.0;
    let view = ui.clip_rect();
    let Some(p) = ui.ctx().pointer_latest_pos() else { return 0.0 };
    let band = BAND.min(view.height() / 4.0);
    let depth = if p.y > view.max.y - band {
        ((p.y - (view.max.y - band)) / band).min(1.0)
    } else if p.y < view.min.y + band && page_top < view.min.y - 0.5 {
        -((view.min.y + band - p.y) / band).min(1.0)
    } else {
        return 0.0;
    };
    let dt = ui.input(|i| i.stable_dt).min(0.1);
    // Down without end, since the page grows under the box; up only as far as the page's top.
    let step = (depth * FASTEST * dt).max(page_top - view.min.y);
    ui.scroll_with_delta(vec2(0.0, -step));
    ui.ctx().request_repaint();
    step / zoom.max(0.01)
}

/// How far ahead of where the page now is a dragged box must be put, in page points, given the
/// scroll asked for this frame (`pull`). The page shows a scroll two frames after it is asked for,
/// so last frame's is still to come as well.
fn pull_to_come(ui: &Ui, id: egui::Id, pull: f32) -> f32 {
    let last = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0);
    ui.data_mut(|d| d.insert_temp(id, pull));
    pull + last
}

/// Where a box being moved goes: under the pointer, held at the same place it was taken hold of.
/// That place, relative to the box in page points, is kept under `id` for the length of the drag.
/// Placing the box from the pointer, rather than adding up the pointer's movements, means a box
/// that could not follow for a while (stopped at the page's edge, or at the end of the scroll)
/// is back under the pointer as soon as the pointer comes back. `at` is where the box is now,
/// `page_min` the page's corner on screen, and `pull` how far the page is being scrolled under it.
#[allow(clippy::too_many_arguments)]
fn moved_to(ui: &Ui, id: egui::Id, page_min: egui::Pos2, at: (f32, f32), started: bool, zoom: f32, pull: f32, snap: Option<f32>) -> (f32, f32) {
    let zoom = zoom.max(0.01);
    let on_page = |p: egui::Pos2| ((p.x - page_min.x) / zoom, (p.y - page_min.y) / zoom);
    let Some(now) = ui.ctx().pointer_latest_pos() else { return at };
    let kept = if started { None } else { ui.data(|d| d.get_temp::<(f32, f32)>(id)) };
    let grab = kept.unwrap_or_else(|| {
        let from = on_page(ui.input(|i| i.pointer.press_origin()).unwrap_or(now));
        let grab = (from.0 - at.0, from.1 - at.1);
        ui.data_mut(|d| d.insert_temp(id, grab));
        grab
    });
    let pull = pull_to_come(ui, id.with("pull"), if started { 0.0 } else { pull });
    let p = on_page(now);
    let free = (p.0 - grab.0, p.1 + pull - grab.1);
    match snap {
        Some(step) => (to_grid(free.0, step), to_grid(free.1, step)),
        None => free,
    }
}

/// A picture that was taken hold of in a box shared with other blocks.
#[derive(Clone, Debug)]
struct PictureLift {
    /// The box it is in.
    container: usize,
    /// The picture's block, the one the pointer took hold of.
    block: usize,
    /// The blocks that go with it: the picture alone, or the whole of a printout.
    blocks: std::ops::Range<usize>,
    /// Where they are drawn, on screen.
    rect: Rect,
    /// Taken hold of and dragged, rather than taken out from the menu where it stands.
    drag: bool,
}

/// The file a printout page was made from, read from the page's picture: `assets/a.pdf` for
/// `assets/a.pdf.printout-003.png`. `None` for any other block.
fn printout_source(block: &Block) -> Option<&str> {
    let Block::Image { src, .. } = block else { return None };
    crate::picture_text::printout_source(src)
}

/// The blocks of the printout that `block` is a page of, within `range`: every page made from
/// the same file next to it, and the attachment card above the first page when it is the card
/// of that file. A printout is one thing on the page, as in OneNote: taking hold of any page
/// moves all of it. `None` when `block` is not a printout page.
pub(crate) fn printout_blocks(blocks: &[Block], range: &std::ops::Range<usize>, block: usize) -> Option<std::ops::Range<usize>> {
    let source = printout_source(blocks.get(block)?)?;
    let same = |i: usize| blocks.get(i).and_then(printout_source) == Some(source);
    let mut start = block;
    while start > range.start && same(start - 1) {
        start -= 1;
    }
    let mut end = block + 1;
    while end < range.end && same(end) {
        end += 1;
    }
    // The card is the file's icon, `assets/a.pdf.svg`, or words linking to the file.
    let card = |b: &Block| match b {
        Block::Image { src, .. } => src.strip_suffix(".svg") == Some(source),
        Block::Paragraph(spans, _) => {
            spans.iter().any(|s| s.link.as_deref() == Some(source) || s.image.as_deref().and_then(|i| i.strip_suffix(".svg")) == Some(source))
        }
        _ => false,
    };
    if start > range.start && blocks.get(start - 1).is_some_and(card) {
        start -= 1;
    }
    Some(start..end)
}

/// Where a picture being moved was taken hold of, kept for the length of the drag. Keyed by the
/// picture's block, which does not change when its box is split off, where the box's own number
/// does.
fn picture_grab_id(ui: &Ui, block: usize) -> Id {
    ui.id().with(("grab-picture", block))
}

/// A click on a picture: a second one within three quarters of a second opens the picture's
/// link, if it has one.
fn picture_clicked(ui: &Ui, blocks: &[Block], page_dir: &std::path::Path, block: usize, link: &mut Option<String>) {
    let now = ui.input(|input| input.time);
    let prior = ui.data(|data| data.get_temp::<(usize, f64)>(crate::preview::object_click_state_id()));
    let is_double = prior.is_some_and(|(previous, at)| previous == block && now - at <= 0.75);
    if is_double {
        ui.data_mut(|data| data.remove::<(usize, f64)>(crate::preview::object_click_state_id()));
        if let Some(href) = blocks.get(block).and_then(|block| crate::preview::object_link(block, page_dir)) {
            *link = Some(href);
        }
    } else {
        ui.data_mut(|data| data.insert_temp(crate::preview::object_click_state_id(), (block, now)));
    }
}

/// The boxes that replace `whole`, which holds `range`, when the picture in `lifted` (one block,
/// or a printout's card and pages) is taken out into a box of its own: the blocks before it, the
/// picture, the blocks after it. A part
/// with nothing in it is left out. Also says which of the boxes is the picture's.
///
/// Every part keeps the place it was drawn at, so the page looks the same afterwards. The
/// picture's box is as wide as the picture and sits where the picture is (`picture`, on the
/// screen, with the page's corner at `origin`). The blocks after it start where the first of them
/// was drawn (`next_top`, a screen y), or just under the picture when that is not known.
fn lift_out(
    whole: Container,
    range: std::ops::Range<usize>,
    lifted: std::ops::Range<usize>,
    origin: Pos2,
    zoom: f32,
    picture: Rect,
    next_top: Option<f32>,
) -> (Vec<Container>, usize) {
    /// What the page leaves between one block and the next, in page points.
    const BETWEEN: f32 = 6.0;
    let zoom = zoom.max(0.01);
    // A box's first block has its header row above the box's bar, so a box's words start that row
    // and a handle below its top. Left at a handle alone, the picture and the words after it each
    // dropped a row as they came out.
    let above = HANDLE + crate::block_emoji::HEADER_ROW;
    let mut parts = Vec::with_capacity(3);
    let piece = |x, y, width, blocks| Container { group: whole.group, ..Container::new(x, y, width, blocks) };
    let before = lifted.start - range.start;
    if before > 0 {
        parts.push(piece(whole.x, whole.y, whole.width, before));
    }
    let picture_at = parts.len();
    // The box's inside starts a pad in from its left edge and a handle's height below its top.
    parts.push(piece((picture.min.x - origin.x) / zoom - PAD, (picture.min.y - origin.y) / zoom - above, picture.width() / zoom, lifted.len()));
    let after = range.end - lifted.end;
    if after > 0 {
        let top = next_top.map_or(picture.max.y + BETWEEN * zoom, |y| y.max(picture.max.y));
        parts.push(piece(whole.x, (top - origin.y) / zoom - above, whole.width, after));
    }
    (parts, picture_at)
}

/// `value` on the nearest line of a grid `step` apart, counted from the page's origin.
fn to_grid(value: f32, step: f32) -> f32 {
    (value / step).round() * step
}

/// Whether the pointer is over open paper, not over a box.
fn at_open_paper(ui: &Ui, frames: &[Rect]) -> bool {
    ui.ctx().pointer_latest_pos().is_some_and(|p| !frames.iter().any(|f| f.expand(3.0).contains(p)))
}

/// Where a box started by a click at `at` on open paper goes, in the page's own points: its words
/// begin under the pointer. The page is drawn at `zoom` from `area`'s corner, so the distance on
/// the screen is divided by it; taken as it was, a click at any zoom but 100 % put the box (and the
/// caret) further from the corner than the pointer, the more so the further out it was. A box's
/// first block has its header row above the box's bar, so the box begins that row higher too:
/// without it the caret stood a row below the pointer.
fn paper_spot(at: Pos2, area: Rect, zoom: f32) -> Pos2 {
    let zoom = zoom.max(0.01);
    let above_words = HANDLE + crate::block_emoji::HEADER_ROW;
    pos2(((at.x - area.min.x) / zoom - PAD).max(0.0), ((at.y - area.min.y) / zoom - above_words).max(0.0))
}

/// Where a box goes for its words to begin at `(x, y)` on the page, in the page's own points: Ink to
/// Text (issue #271) puts the text where the handwriting was. The inverse of [`paper_spot`] at 100 %.
pub fn box_for_words_at(x: f32, y: f32) -> (f32, f32) {
    ((x - PAD).max(0.0), (y - HANDLE - crate::block_emoji::HEADER_ROW).max(0.0))
}

/// How wide the page is for a box started on it, in page points.
fn paper_room(area: Rect, zoom: f32) -> f32 {
    (area.width() / zoom.max(0.01) - 2.0 * PAD).max(container::MIN_WIDTH)
}

/// Starts an empty box at `at`, in the page's own coordinates, and puts the caret in it.
///
/// The block goes on the end of the page's blocks, because the file keeps its blocks in
/// reading order whatever the boxes do with them; the box that holds it is placed where
/// the pointer was.
fn start_a_box(blocks: &mut Vec<Block>, boxes: &mut Vec<Container>, caret: &mut Option<Caret>, at: egui::Pos2, room: f32) {
    // A box of its own needs a width that leaves space to its right, so the page does not
    // turn into one column the moment somebody clicks near the middle. Past the page's right
    // edge the paper goes on, so a box started there gets the usual width.
    let usual = 360.0_f32.max(container::MIN_WIDTH);
    let width = if at.x + container::MIN_WIDTH <= room { (room - at.x).clamp(container::MIN_WIDTH, room).min(usual) } else { usual };
    blocks.push(Block::Paragraph(Vec::new(), Vec::new()));
    let block_idx = blocks.len() - 1;
    let box_idx = boxes.len();
    boxes.push(Container::new(at.x, at.y, width, 1));
    log::debug!("CREATE_BOX: i={} at_pos=({:.0},{:.0}) width={:.0} holds_block={} (triggered by click)", box_idx, at.x, at.y, width, block_idx);
    *caret = Some(pageedit::Caret {
        block: block_idx,
        text: String::new(),
        focus: true,
        selection: (0, 0),
        place: None,
        cell: None,
        span: None,
        inline: None,
    });
}

#[cfg(test)]
mod tests {
    /// A printout's card and pages go together; a picture of another printout, or none, does not.
    #[test]
    fn a_printout_is_its_card_and_every_page() {
        use notecraft_formats::markdown::Block;
        let image = |src: &str| Block::Image { alt: String::new(), src: src.into(), width: None, height: None, emoji: Vec::new() };
        let blocks = vec![
            Block::Paragraph(Vec::new(), Vec::new()),
            image("assets/a.pdf.svg"),
            image("assets/a.pdf.printout-001.png"),
            image("assets/a.pdf.printout-002.png"),
            image("assets/b.pdf.printout-001.png"),
            image("assets/photo.png"),
        ];
        assert_eq!(super::printout_blocks(&blocks, &(0..6), 3), Some(1..4));
        assert_eq!(super::printout_blocks(&blocks, &(0..6), 2), Some(1..4));
        assert_eq!(super::printout_blocks(&blocks, &(2..6), 2), Some(2..4), "not past the box it is in");
        assert_eq!(super::printout_blocks(&blocks, &(0..6), 4), Some(4..5));
        assert_eq!(super::printout_blocks(&blocks, &(0..6), 5), None);
        assert_eq!(super::printout_blocks(&blocks, &(0..6), 1), None, "the card alone is a picture");
    }

    /// A box started on open paper begins under the pointer at every zoom.
    #[test]
    fn a_click_on_open_paper_starts_its_box_under_the_pointer_at_any_zoom() {
        let area = Rect::from_min_size(pos2(100.0, 50.0), vec2(800.0, 600.0));
        for zoom in [0.5_f32, 1.0, 1.05, 2.0] {
            let click = pos2(100.0 + 400.0, 50.0 + 300.0);
            let at = super::paper_spot(click, area, zoom);
            // Where the box's words begin, drawn back on the screen.
            let words = pos2(area.min.x + (at.x + PAD) * zoom, area.min.y + (at.y + crate::block_emoji::HEADER_ROW + HANDLE) * zoom);
            assert!((words - click).length() < 0.01, "at {zoom}: clicked {click:?}, words at {words:?}");
        }
        assert_eq!(super::paper_room(area, 2.0), 400.0 - 2.0 * PAD, "the page is half as many points wide at twice the zoom");
    }

    #[test]
    fn image_detection_covers_standalone_and_inline_images() {
        use notecraft_formats::markdown::{Block, Span};
        assert!(block_has_image(&Block::Image {
            alt: "picture".into(),
            src: "assets/picture.png".into(),
            width: None,
            height: None,
            emoji: Vec::new()
        }));
        assert!(block_has_image(&Block::Paragraph(
            vec![Span { image: Some("assets/picture.png".into()), text: "picture".into(), ..Span::default() }],
            Vec::new()
        )));
        assert!(!block_has_image(&Block::Paragraph(vec![Span { text: "ordinary text".into(), ..Span::default() }], Vec::new())));
    }

    #[test]
    fn only_image_objects_get_resize_handles() {
        assert!(image_can_resize("image"));
        assert!(!image_can_resize("link"));
        assert!(!image_can_resize("file"));
    }

    #[test]
    fn a_date_only_new_page_gets_a_twenty_line_writing_surface() {
        let blocks = page("Monday, 2 November 2026, 05:05\n");
        assert_eq!(container_content_height(&blocks, &(0..1), 24.0, 1.0, false), 462.0);
    }

    /// The writing surface is twenty lines of the page, so it shrinks and grows with the zoom
    /// like the words do. It used to be the same height on screen at every zoom, so zoomed out it
    /// reached far down the page and a printout added then landed far below it.
    #[test]
    fn a_new_page_writing_surface_follows_the_zoom() {
        let blocks = page("Monday, 2 November 2026, 05:05\n");
        assert_eq!(container_content_height(&blocks, &(0..1), 12.0, 0.5, false), 231.0);
        assert_eq!(container_content_height(&blocks, &(0..1), 48.0, 2.0, false), 924.0);
    }

    /// File > Options: Fit the date box. The date box is as tall as the date and a line to write
    /// on, like any other box, at every zoom.
    #[test]
    fn a_fitted_date_box_is_as_tall_as_its_date() {
        let blocks = page("Monday, 2 November 2026, 05:05\n");
        assert_eq!(container_content_height(&blocks, &(0..1), 24.0, 1.0, true), 46.0);
        assert_eq!(container_content_height(&blocks, &(0..1), 12.0, 0.5, true), 23.0);
        assert_eq!(container_content_height(&blocks, &(0..1), 48.0, 2.0, true), 92.0);
    }

    #[test]
    fn an_existing_multi_block_page_keeps_its_content_height() {
        let blocks = page("Monday, 2 November 2026, 05:05\n\ntext\n");
        assert_eq!(container_content_height(&blocks, &(0..2), 46.0, 1.0, false), 68.0);
    }

    #[test]
    fn a_block_with_an_inline_image_keeps_one_line_below_the_object() {
        let blocks = page("text ![picture](assets/picture.png)\n");
        assert_eq!(container_content_height(&blocks, &(0..1), 80.0, 1.0, false), 102.0);
    }

    #[test]
    fn image_resize_preserves_aspect_ratio_for_corners() {
        let resized = resize_image(200.0, 100.0, egui::vec2(40.0, 0.0), 7, false);
        assert_eq!(resized, ImageResize { offset: egui::Vec2::ZERO, width: 240.0, height: 120.0 });
    }

    /// Issue #625: a corner dragged inward on one axis and outward on the other must not jump
    /// between a smaller and a larger picture when the two pulls trade places.
    #[test]
    fn a_corner_drag_across_the_other_diagonal_changes_size_smoothly() {
        // The Welcome banner's bottom-left handle, pulled 60 right (smaller) and down (larger).
        let at = |down: f32| resize_image(690.0, 345.0, egui::vec2(60.0, down), 5, false);
        let (before, after) = (at(28.0), at(32.0));
        assert!((after.width - before.width).abs() <= 8.0, "4 points down moves the size a little: {before:?} -> {after:?}");
        assert!(before.width < 690.0 && after.width < 700.0, "no jump to a much larger picture: {before:?} -> {after:?}");
        assert_eq!(at(28.0), before, "moving back returns to the same size");
        for handle in [0, 2, 5, 7] {
            for step in 0..400 {
                let (x, y) = ((step % 20) as f32 * 6.0 - 60.0, (step / 20) as f32 * 6.0 - 60.0);
                let here = resize_image(200.0, 100.0, egui::vec2(x, y), handle, false);
                for next in [egui::vec2(x + 1.0, y), egui::vec2(x, y + 1.0)] {
                    let there = resize_image(200.0, 100.0, next, handle, false);
                    assert!(
                        (there.width - here.width).abs() <= 2.5,
                        "corner {handle}: one point of pointer movement at ({x}, {y}) changes the width by at most a few points: {here:?} -> {there:?}"
                    );
                    assert!((there.width / there.height - 2.0).abs() < 1e-3, "corner {handle} keeps the aspect ratio");
                }
            }
        }
    }

    #[test]
    fn image_resize_allows_free_corner_scaling_with_shift() {
        let resized = resize_image(200.0, 100.0, egui::vec2(40.0, 20.0), 7, true);
        assert_eq!(resized, ImageResize { offset: egui::Vec2::ZERO, width: 240.0, height: 120.0 });
    }

    #[test]
    fn image_resize_moves_left_and_top_edges_with_the_picture() {
        let resized = resize_image(200.0, 100.0, egui::vec2(20.0, 10.0), 0, true);
        assert_eq!(resized, ImageResize { offset: egui::vec2(20.0, 10.0), width: 180.0, height: 90.0 });
    }

    #[test]
    fn image_resize_changes_only_the_horizontal_edge_axis() {
        let left = resize_image(200.0, 100.0, egui::vec2(20.0, 35.0), 3, false);
        let right = resize_image(200.0, 100.0, egui::vec2(20.0, 35.0), 4, false);
        assert_eq!(left, ImageResize { offset: egui::vec2(20.0, 0.0), width: 180.0, height: 100.0 });
        assert_eq!(right, ImageResize { offset: egui::Vec2::ZERO, width: 220.0, height: 100.0 });
    }

    #[test]
    fn image_resize_changes_only_the_vertical_edge_axis() {
        let top = resize_image(200.0, 100.0, egui::vec2(35.0, 20.0), 1, false);
        let bottom = resize_image(200.0, 100.0, egui::vec2(35.0, 20.0), 6, false);
        assert_eq!(top, ImageResize { offset: egui::vec2(0.0, 20.0), width: 200.0, height: 80.0 });
        assert_eq!(bottom, ImageResize { offset: egui::Vec2::ZERO, width: 200.0, height: 120.0 });
    }

    #[test]
    fn image_resize_each_edge_stretches_only_in_its_direction() {
        let left = resize_image(200.0, 100.0, egui::vec2(-30.0, 45.0), 3, false);
        let right = resize_image(200.0, 100.0, egui::vec2(30.0, 45.0), 4, false);
        let top = resize_image(200.0, 100.0, egui::vec2(45.0, -20.0), 1, false);
        let bottom = resize_image(200.0, 100.0, egui::vec2(45.0, 20.0), 6, false);

        assert_eq!(left, ImageResize { offset: egui::vec2(-30.0, 0.0), width: 230.0, height: 100.0 });
        assert_eq!(right, ImageResize { offset: egui::Vec2::ZERO, width: 230.0, height: 100.0 });
        assert_eq!(top, ImageResize { offset: egui::vec2(0.0, -20.0), width: 200.0, height: 120.0 });
        assert_eq!(bottom, ImageResize { offset: egui::Vec2::ZERO, width: 200.0, height: 120.0 });
    }

    #[test]
    fn image_resize_edges_shrink_without_changing_the_other_dimension() {
        let left = resize_image(200.0, 100.0, egui::vec2(35.0, -45.0), 3, false);
        let right = resize_image(200.0, 100.0, egui::vec2(-35.0, -45.0), 4, false);
        let top = resize_image(200.0, 100.0, egui::vec2(-45.0, 25.0), 1, false);
        let bottom = resize_image(200.0, 100.0, egui::vec2(-45.0, -25.0), 6, false);

        assert_eq!(left, ImageResize { offset: egui::vec2(35.0, 0.0), width: 165.0, height: 100.0 });
        assert_eq!(right, ImageResize { offset: egui::Vec2::ZERO, width: 165.0, height: 100.0 });
        assert_eq!(top, ImageResize { offset: egui::vec2(0.0, 25.0), width: 200.0, height: 75.0 });
        assert_eq!(bottom, ImageResize { offset: egui::Vec2::ZERO, width: 200.0, height: 75.0 });
    }

    #[test]
    fn image_resize_edges_enforce_the_minimum_dimension() {
        let left = resize_image(20.0, 100.0, egui::vec2(100.0, 50.0), 3, false);
        let right = resize_image(20.0, 100.0, egui::vec2(-100.0, 50.0), 4, false);
        let top = resize_image(100.0, 20.0, egui::vec2(50.0, 100.0), 1, false);
        let bottom = resize_image(100.0, 20.0, egui::vec2(50.0, -100.0), 6, false);

        assert_eq!(left.width, 16.0);
        assert_eq!(left.height, 100.0);
        assert_eq!(left.offset, egui::vec2(4.0, 0.0));
        assert_eq!(right.width, 16.0);
        assert_eq!(right.height, 100.0);
        assert_eq!(top.width, 100.0);
        assert_eq!(top.height, 16.0);
        assert_eq!(top.offset, egui::vec2(0.0, 4.0));
        assert_eq!(bottom.width, 100.0);
        assert_eq!(bottom.height, 16.0);
    }

    #[test]
    fn a_corner_keeps_its_aspect_ratio_and_anchor_at_the_minimum() {
        let corner = resize_image(200.0, 100.0, egui::vec2(300.0, 150.0), 0, false);
        assert_eq!(corner, ImageResize { offset: egui::vec2(168.0, 84.0), width: 32.0, height: 16.0 });
    }

    #[test]
    fn image_resize_corners_are_the_only_handles_that_change_both_dimensions() {
        for handle in [0, 2, 5, 7] {
            let resized = resize_image(200.0, 100.0, egui::vec2(30.0, 20.0), handle, true);
            assert_ne!(resized.width, 200.0, "corner {handle} changes width");
            assert_ne!(resized.height, 100.0, "corner {handle} changes height");
        }
    }

    /// A box that holds the heading repeating the page title does not carry it when copied.
    ///
    /// The editor hides that heading where it stands, because the title area is already
    /// drawing it, but the rule that hides one only looks at the first block of the page.
    /// A copy pasted anywhere else is no longer the first block, so it was drawn, and the
    /// page showed its title twice. The owner found a page with two boxes doing exactly
    /// that, one showing the heading and one not.
    #[test]
    fn a_copied_box_leaves_the_title_behind() {
        use notecraft_formats::markdown::{self, Block};
        let blocks = markdown::parse(
            "# My page

words

more
",
        );
        assert!(matches!(blocks.first(), Some(Block::Heading { level: 1, .. })), "the page starts with its title: {blocks:?}");
        assert!(crate::pageedit::is_title_echo(&blocks, 0, "My page"), "and that heading repeats the title");
        assert!(!crate::pageedit::is_title_echo(&blocks, 1, "My page"), "the words after it are not the title");
        // A box starting at block 0 hands on everything after the heading.
        let whole = 0..blocks.len();
        let kept = if crate::pageedit::is_title_echo(&blocks, whole.start, "My page") { whole.start + 1..whole.end } else { whole };
        let held = blocks.get(kept).unwrap_or_default();
        let markdown = notecraft_formats::render::blocks_to_markdown(held);
        assert!(
            !markdown.contains("My page"),
            "the title is not in what was copied:
{markdown}"
        );
        assert!(
            markdown.contains("words") && markdown.contains("more"),
            "but the words are:
{markdown}"
        );
    }

    use super::*;
    use crate::theme::Theme;
    use notecraft_formats::markdown;

    fn page(md: &str) -> Vec<Block> {
        markdown::parse(md)
    }

    #[test]
    fn removing_a_container_takes_its_blocks_with_it() {
        let mut blocks = page("one\n\ntwo\n\nthree\n\nfour\n");
        let mut boxes = vec![Container::new(0.0, 0.0, 300.0, 1), Container::new(0.0, 50.0, 300.0, 2), Container::new(0.0, 120.0, 300.0, 1)];
        assert!(remove_container(&mut blocks, &mut boxes, 1));
        assert_eq!(boxes.iter().map(|b| b.blocks).collect::<Vec<_>>(), vec![1, 1]);
        let md = notecraft_formats::render::blocks_to_markdown(&blocks);
        assert!(md.contains("one") && md.contains("four"), "the others stay: {md}");
        assert!(!md.contains("two") && !md.contains("three"), "its own blocks are gone: {md}");
        assert_eq!(boxes.iter().map(|b| b.blocks).sum::<usize>(), blocks.len(), "every block is still in a box");
    }

    fn caret_at(block: usize) -> Option<Caret> {
        Some(Caret { block, text: String::new(), focus: false, selection: (0, 0), place: None, cell: None, span: None, inline: None })
    }

    /// Issue #21: a box clicked into and left with nothing written in it goes, and the caret,
    /// now in a box after it, stays on the same line of words.
    #[test]
    fn a_blank_box_the_caret_left_goes() {
        let mut blocks = page("one\n\ntwo\n");
        blocks.insert(1, Block::Paragraph(Vec::new(), Vec::new()));
        blocks.insert(2, Block::Paragraph(Vec::new(), Vec::new()));
        let mut boxes = vec![Container::new(0.0, 0.0, 300.0, 1), Container::new(0.0, 50.0, 300.0, 2), Container::new(0.0, 120.0, 300.0, 1)];
        // The caret has moved on to "two", in the last box.
        let mut caret = caret_at(3);
        assert_eq!(drop_if_blank(&mut blocks, &mut boxes, &mut caret, 1), Some(1..3));
        assert_eq!(boxes.len(), 2);
        assert_eq!(boxes.iter().map(|b| b.blocks).sum::<usize>(), blocks.len(), "every block is still in a box");
        let c = caret.expect("the caret stays");
        assert_eq!(crate::pageedit::text_for_caret(&blocks, c.block), "two", "the caret is still on its words");
    }

    /// A box with anything in it stays, however little: one letter, a picture, a rule, a table,
    /// a to-do box with nothing beside it yet.
    #[test]
    fn a_box_with_anything_in_it_stays() {
        for md in ["x\n", "![a](assets/a.png)\n", "---\n", "| a |\n|---|\n| b |\n", "- [ ] \n"] {
            let mut blocks = page(md);
            blocks.push(Block::Paragraph(Vec::new(), Vec::new()));
            let n = blocks.len();
            let mut boxes = vec![Container::new(0.0, 0.0, 300.0, n)];
            let mut caret = None;
            assert_eq!(drop_if_blank(&mut blocks, &mut boxes, &mut caret, 0), None, "{md:?} keeps its box");
            assert_eq!(boxes.len(), 1);
            assert_eq!(blocks.len(), n);
        }
    }

    /// A box marked on purpose with no words in it stays when the caret leaves: emoji in its
    /// header, a library style on its empty item, or an empty to-do task. All were deleted
    /// as blank. A box with no mark at all still goes.
    #[test]
    fn a_box_marked_on_purpose_with_no_words_stays() {
        let marked = [
            Block::Paragraph(Vec::new(), vec!["\u{1F600}".to_string()]),
            Block::Item { ordered: false, number: 0, task: None, depth: 0, spans: Vec::new(), emoji: Vec::new(), style: Some("stars".to_string()) },
            Block::Item { ordered: false, number: 0, task: Some(false), depth: 0, spans: Vec::new(), emoji: Vec::new(), style: None },
        ];
        for block in marked {
            let mut blocks = vec![block];
            let mut boxes = vec![Container::new(0.0, 0.0, 300.0, 1)];
            let mut caret = None;
            assert_eq!(drop_if_blank(&mut blocks, &mut boxes, &mut caret, 0), None, "{:?} keeps its box", blocks[0]);
            assert_eq!(boxes.len(), 1);
            assert_eq!(blocks.len(), 1);
            assert!(!holds_nothing(&blocks, &(0..1)), "and it is not held as nothing");
        }
        // The control: a truly blank box, no emoji, style or task, still disappears.
        let mut blocks = vec![Block::Paragraph(Vec::new(), Vec::new())];
        let mut boxes = vec![Container::new(0.0, 0.0, 300.0, 1)];
        let mut caret = None;
        assert!(holds_nothing(&blocks, &(0..1)), "a blank box is held as nothing");
        assert_eq!(drop_if_blank(&mut blocks, &mut boxes, &mut caret, 0), Some(0..1));
        assert!(boxes.is_empty() && blocks.is_empty(), "the blank box and its block go");
    }

    /// The box the caret is still in is being written in, even when it is still blank.
    #[test]
    fn the_box_the_caret_is_in_stays() {
        let mut blocks = vec![Block::Paragraph(Vec::new(), Vec::new())];
        let mut boxes = vec![Container::new(0.0, 0.0, 300.0, 1)];
        let mut caret = caret_at(0);
        assert_eq!(drop_if_blank(&mut blocks, &mut boxes, &mut caret, 0), None);
        assert_eq!(boxes.len(), 1);
        // Once the caret is gone, Escape say, the blank box goes and the page is bare paper.
        let mut caret = None;
        assert_eq!(drop_if_blank(&mut blocks, &mut boxes, &mut caret, 0), Some(0..1));
        assert!(boxes.is_empty() && blocks.is_empty());
    }

    /// Backspace at the start of a box's last line takes the line into the box before, and
    /// leaves a box that holds no block at all. It goes too, and no block moves.
    #[test]
    fn a_box_left_holding_no_block_goes() {
        let mut blocks = page("one\n\ntwo\n");
        let mut boxes = vec![Container::new(0.0, 0.0, 300.0, 1), Container::new(0.0, 50.0, 300.0, 0), Container::new(0.0, 90.0, 300.0, 1)];
        let mut caret = caret_at(1);
        assert_eq!(drop_if_blank(&mut blocks, &mut boxes, &mut caret, 1), Some(1..1));
        assert_eq!(boxes.len(), 2);
        assert_eq!(blocks.len(), 2, "no block went with it");
        assert_eq!(caret.map(|c| c.block), Some(1), "the caret did not move");
    }

    /// A box number past the end changes nothing.
    #[test]
    fn nothing_to_drop_changes_nothing() {
        let mut blocks = page("one\n");
        let mut boxes = vec![Container::new(0.0, 0.0, 300.0, 1)];
        let mut caret = None;
        assert_eq!(drop_if_blank(&mut blocks, &mut boxes, &mut caret, 5), None);
        assert_eq!(boxes.len(), 1);
        assert_eq!(blocks.len(), 1);
    }

    #[test]
    fn removing_a_container_that_is_not_there_changes_nothing() {
        let mut blocks = page("one\n\ntwo\n");
        let mut boxes = vec![Container::new(0.0, 0.0, 300.0, 2)];
        assert!(!remove_container(&mut blocks, &mut boxes, 3));
        assert_eq!((blocks.len(), boxes.len()), (2, 1));
        // Counts that do not fit the blocks are refused too, rather than cutting the wrong ones.
        let mut odd = vec![Container::new(0.0, 0.0, 300.0, 5)];
        assert!(!remove_container(&mut blocks, &mut odd, 0));
        assert_eq!(blocks.len(), 2);
    }

    #[test]
    fn a_page_with_no_arrangement_is_one_container() {
        let t = Theme::DEFAULT.tokens();
        let mut blocks = page("one\n\ntwo\n\nthree\n");
        let mut boxes: Vec<Container> = Vec::new();
        let mut caret = None;
        let ctx = egui::Context::default();
        let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| {
            crate::fonts::install_once(ui.ctx());
            let out = show(
                ui,
                &mut blocks,
                &mut boxes,
                &mut caret,
                std::path::Path::new("."),
                &t,
                Some(notecraft_model::Dir::Ltr),
                &mut Default::default(),
                &mut Default::default(),
                &mut None,
                "",
                1.0,
                None,
                None,
            );
            assert!(!out.boxes, "nothing was dragged");
        });
        frame.textures_delta.clear();
        assert_eq!(boxes.len(), 1, "one box holding the page");
        assert_eq!(boxes.first().map(|b| b.blocks), Some(3));
    }

    #[test]
    fn the_blocks_of_each_container_are_the_ones_it_says() {
        let t = Theme::DEFAULT.tokens();
        let mut blocks = page("one\n\ntwo\n\nthree\n");
        let mut boxes = vec![Container::new(0.0, 0.0, 200.0, 1), Container::new(220.0, 0.0, 200.0, 2)];
        let mut caret = None;
        let ctx = egui::Context::default();
        let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| {
            crate::fonts::install_once(ui.ctx());
            show(
                ui,
                &mut blocks,
                &mut boxes,
                &mut caret,
                std::path::Path::new("."),
                &t,
                Some(notecraft_model::Dir::Ltr),
                &mut Default::default(),
                &mut Default::default(),
                &mut None,
                "",
                1.0,
                None,
                None,
            );
        });
        frame.textures_delta.clear();
        // The arrangement is kept as it was, because it accounts for every block.
        assert_eq!(boxes.len(), 2);
        assert_eq!(container::blocks_of(&boxes, 0), 0..1);
        assert_eq!(container::blocks_of(&boxes, 1), 1..3);
    }

    #[test]
    fn an_arrangement_that_does_not_match_the_page_is_not_trusted() {
        let t = Theme::DEFAULT.tokens();
        let mut blocks = page("one\n\ntwo\n\nthree\n\nfour\n");
        // Three blocks accounted for, four on the page: the page was edited elsewhere.
        let mut boxes = vec![Container::new(0.0, 0.0, 200.0, 1), Container::new(220.0, 0.0, 200.0, 2)];
        let mut caret = None;
        let ctx = egui::Context::default();
        let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| {
            crate::fonts::install_once(ui.ctx());
            show(
                ui,
                &mut blocks,
                &mut boxes,
                &mut caret,
                std::path::Path::new("."),
                &t,
                Some(notecraft_model::Dir::Ltr),
                &mut Default::default(),
                &mut Default::default(),
                &mut None,
                "",
                1.0,
                None,
                None,
            );
        });
        frame.textures_delta.clear();
        assert_eq!(boxes.len(), 1, "everything in one box rather than losing a block");
        assert_eq!(boxes.first().map(|b| b.blocks), Some(4));
    }

    /// Issue #344: a picture taken out of a box it shares with other blocks. The words before
    /// stay put, the picture's box is where the picture was, and the words after stay where the
    /// first of them was drawn: nothing on the page moves.
    #[test]
    fn splitting_a_grouped_box_preserves_the_group_on_every_part() {
        let whole = Container { group: 6, ..Container::new(40.0, 20.0, 400.0, 5) };
        let origin = pos2(100.0, 50.0);
        let picture = Rect::from_min_size(pos2(146.0, 154.0), vec2(200.0, 120.0));
        let (parts, _) = lift_out(whole, 0..5, 2..3, origin, 1.0, picture, Some(290.0));
        assert_eq!(parts.iter().map(|c| c.group).collect::<Vec<_>>(), vec![6, 6, 6]);
    }

    #[test]
    fn lifting_a_picture_out_of_a_shared_box_keeps_every_part_where_it_was() {
        let whole = Container::new(40.0, 20.0, 400.0, 5);
        // The page's corner is at (100, 50); the box's inside starts at 100+40+6, 50+20+24+14: a
        // header row and a handle below the box's top.
        let origin = pos2(100.0, 50.0);
        let picture = Rect::from_min_size(pos2(146.0, 154.0), vec2(200.0, 120.0));
        let (parts, at) = lift_out(whole, 0..5, 2..3, origin, 1.0, picture, Some(290.0));
        assert_eq!(parts.iter().map(|c| c.blocks).collect::<Vec<_>>(), vec![2, 1, 2], "words, picture, words");
        assert_eq!(at, 1);
        assert_eq!(parts[0], Container::new(40.0, 20.0, 400.0, 2), "the words before keep the box's place and width");
        assert_eq!((parts[1].x, parts[1].y, parts[1].width), (40.0, 66.0, 200.0), "the picture's box starts where the picture is drawn");
        assert_eq!((parts[2].x, parts[2].y, parts[2].width), (40.0, 202.0, 400.0), "the words after start where they were drawn");
    }

    #[test]
    fn lifting_the_first_or_last_picture_leaves_no_empty_box() {
        let whole = Container::new(0.0, 0.0, 300.0, 3);
        let picture = Rect::from_min_size(pos2(6.0, 14.0), vec2(150.0, 80.0));
        let (first, at) = lift_out(whole, 0..3, 0..1, pos2(0.0, 0.0), 1.0, picture, Some(100.0));
        assert_eq!((first.iter().map(|c| c.blocks).collect::<Vec<_>>(), at), (vec![1, 2], 0));
        let (last, at) = lift_out(whole, 0..3, 2..3, pos2(0.0, 0.0), 1.0, picture, None);
        assert_eq!((last.iter().map(|c| c.blocks).collect::<Vec<_>>(), at), (vec![2, 1], 1));
    }

    #[test]
    fn lifting_a_picture_follows_the_zoom_and_never_loses_a_block() {
        let whole = Container::new(0.0, 0.0, 300.0, 4);
        // At 200 % the picture is drawn twice as far from the corner and twice as big.
        let picture = Rect::from_min_size(pos2(24.0, 116.0), vec2(300.0, 160.0));
        let (parts, _) = lift_out(whole, 0..4, 1..2, pos2(0.0, 0.0), 2.0, picture, Some(310.0));
        assert_eq!((parts[1].x, parts[1].y, parts[1].width), (6.0, 20.0, 150.0), "page points, not screen points");
        assert_eq!(parts[2].y, 117.0);
        assert_eq!(parts.iter().map(|c| c.blocks).sum::<usize>(), 4);
        // A box that is only a picture and a line, lifted below a range that starts later.
        let (parts, _) = lift_out(Container::new(0.0, 0.0, 300.0, 2), 3..5, 4..5, pos2(0.0, 0.0), 1.0, picture, None);
        assert_eq!(parts.iter().map(|c| c.blocks).collect::<Vec<_>>(), vec![1, 1]);
    }
}
