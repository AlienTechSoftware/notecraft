//! The page's own menu, under the right button.
//!
//! Nothing is laid over the page to carry it. A widget that senses clicks would take the
//! primary click away from the words, the ink and the caret - the same mistake that made
//! seven of eight pens unusable an hour earlier - and a widget that does not sense clicks
//! cannot carry a context menu at all. So the secondary click is watched for directly and
//! the menu is drawn where it fell.
//!
//! It is drawn the way OneNote draws one: a picture beside each entry, and the mini toolbar
//! floating over it ([`crate::floating`]).

use crate::floating::{self, Glyph};
use crate::icons::Icon;
use crate::pageedit::{Across, Caret};
use crate::ribbon::Act;
use crate::ribbon_icons::Mark;
use crate::theme::Tokens;
use egui::Ui;
use notecraft_formats::Block;

/// Where the menu is open, if it is: the point or the block it was opened over. Kept in the
/// ui's own store so it survives frames without the window having to hold it.
fn state(ui: &Ui) -> Option<egui::Rect> {
    ui.data(|d| d.get_temp::<egui::Rect>(id()))
}

fn id() -> egui::Id {
    egui::Id::new("page-menu")
}

/// Whether the page's menu is open.
pub fn is_open(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<egui::Rect>(id()).is_some())
}

/// The widget that had the keyboard when the menu was opened from it, to give it back.
fn return_id() -> egui::Id {
    id().with("return-focus")
}

fn touch_menu_id() -> egui::Id {
    id().with("touch")
}

fn touch_released(ui: &Ui) -> bool {
    ui.input(|i| i.events.iter().any(|event| matches!(event, egui::Event::Touch { phase: egui::TouchPhase::End, .. })))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TouchSelection {
    SingleBlock,
    Spanning,
}

/// The touch toolbar only offers formatting for real selections the inline editor can change.
pub(crate) fn touch_selection(blocks: &[Block], caret: Option<&Caret>, across: Option<Across>) -> Option<TouchSelection> {
    let supports_inline = |block: &Block| matches!(block, Block::Heading { .. } | Block::Paragraph(..) | Block::Quote(..) | Block::Item { .. });
    if let Some(span) = across.filter(|span| !span.inside_one_block()) {
        return span.blocks().all(|index| blocks.get(index).is_some_and(supports_inline)).then_some(TouchSelection::Spanning);
    }
    let caret = caret?;
    (caret.cell.is_none() && caret.selection.0 != caret.selection.1 && blocks.get(caret.block).is_some_and(supports_inline))
        .then_some(TouchSelection::SingleBlock)
}

fn text_bar_model(fonts: floating::FontBoxes, selection: Option<TouchSelection>) -> floating::Bar {
    let mut bar = floating::text_bar_with_fonts(fonts);
    if selection == Some(TouchSelection::Spanning) {
        // Block conversion and tags only change the caret's block. Don't present them as
        // range formatting; inline formatting and list indentation already handle spans.
        for row in &mut bar.rows {
            row.retain(|button| !matches!(button.act, Act::Block(_) | Act::Tag(_)));
        }
    }
    bar
}

fn text_bar(ui: &Ui, id: egui::Id, anchor: egui::Rect, selection: Option<TouchSelection>, t: &Tokens, acts: &mut Vec<Act>) -> floating::BarOut {
    let fonts = ui.data(|d| d.get_temp::<floating::FontBoxes>(egui::Id::new(floating::FONT_BOXES_KEY))).unwrap_or_default();
    floating::show_bar(ui.ctx(), id, anchor, &text_bar_model(fonts, selection), t, acts)
}

/// Touch selection has its own formatting toolbar. A hold that opens the context menu takes
/// precedence, and a tap outside the toolbar dismisses it without changing how the editor selects.
pub(crate) fn show_touch_selection(ui: &Ui, body: egui::Rect, selection: Option<TouchSelection>, t: &Tokens, acts: &mut Vec<Act>) {
    let bar_id = id().with("touch-selection");
    if selection.is_none() || is_open(ui.ctx()) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        ui.data_mut(|d| d.remove::<egui::Pos2>(bar_id));
        return;
    }
    let pointer = ui.input(|i| i.pointer.interact_pos());
    let opened = pointer
        .filter(|at| touch_released(ui) && body.contains(*at) && ui.ctx().layer_id_at(*at).is_none_or(|layer| layer.order < egui::Order::Foreground));
    if let Some(at) = opened {
        ui.data_mut(|d| d.insert_temp(bar_id, at));
    }
    let Some(at) = ui.data(|d| d.get_temp::<egui::Pos2>(bar_id)) else { return };
    let bar = text_bar(ui, bar_id, egui::Rect::from_pos(at), selection, t, acts);
    if bar.picked || (opened.is_none() && ui.input(|i| i.pointer.any_click()) && pointer.is_some_and(|p| !bar.contains(p))) {
        ui.data_mut(|d| d.remove::<egui::Pos2>(bar_id));
    }
}

/// Take Escape before the ink and table editors release their selection.
pub(crate) fn handle_escape(ctx: &egui::Context) {
    if is_open(ctx) && !egui::Popup::is_any_open(ctx) && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        close(ctx, false);
    }
}

fn close(ctx: &egui::Context, out: bool) {
    let back = ctx.data_mut(|d| {
        d.remove::<Target>(id().with("target"));
        d.remove::<egui::Rect>(id());
        d.remove::<bool>(touch_menu_id());
        let back = d.get_temp::<egui::Id>(return_id());
        d.remove::<egui::Id>(return_id());
        back
    });
    if let Some(back) = back {
        ctx.memory_mut(|m| {
            if !out || m.focused().is_none() {
                m.request_focus(back);
            }
        });
    }
}

type Cells = ((usize, usize), (usize, usize));

#[derive(Clone, Copy, Default)]
enum Target {
    #[default]
    Page,
    Ink,
    Cells(Cells),
}

/// What the caret's table and the picked cells are like now, for the Table submenu: what its
/// Properties show, and whether there is anything to merge or to split.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellsNow {
    pub borders: bool,
    pub align: Option<notecraft_model::tablecols::Align>,
    pub can_merge: bool,
    pub can_split: bool,
}

pub(crate) fn offer_cells(ui: &Ui, cells: Cells) {
    ui.data_mut(|d| d.insert_temp(id().with("cells"), cells));
}

/// Give a selected stroke first refusal, before a picture or a table underneath.
pub(crate) fn claim_ink(ui: &Ui, held: Option<egui::Rect>) -> bool {
    let Some(rect) = held else {
        return false;
    };
    let pointer = ui.input(|i| i.pointer.secondary_clicked());
    let keys = !pointer && !is_open(ui.ctx()) && !ui.ctx().egui_wants_keyboard_input() && floating::menu_keys_pressed(ui.ctx());
    if !pointer && !keys {
        return false;
    }
    let at = if pointer { egui::Rect::from_pos(ui.ctx().pointer_latest_pos().unwrap_or(rect.center())) } else { rect };
    ui.data_mut(|d| {
        d.insert_temp(id(), at);
        d.insert_temp(id().with("ink"), true);
    });
    if keys {
        floating::focus_first_row(ui.ctx(), id());
    }
    true
}

/// Draws the page's menu when the page has been right-clicked, or asked for its menu from the
/// keyboard (Shift+F10 or the Menu key while the caret is in the page, issue #380), and puts
/// what was picked into `acts`.
#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut Ui,
    body: egui::Rect,
    acts: &mut Vec<Act>,
    t: &Tokens,
    locked: bool,
    sortable: bool,
    backgrounds: &[(usize, &str)],
    spelling: Option<&crate::spelling::SpellMenu>,
    cells_now: Option<CellsNow>,
) {
    // A right click on a container belongs to the container's own menu. Close this one if it
    // was open, and leave the click alone.
    let ink = ui.data_mut(|d| d.remove_temp::<bool>(id().with("ink"))).unwrap_or(false);
    let cells = ui.data_mut(|d| d.remove_temp::<Cells>(id().with("cells")));
    if !ink && crate::containers::took_right_click(ui.ctx()) {
        close(ui.ctx(), true);
        return;
    }
    // A touch release supplies a click position even when PointerGone ended its hover.
    let pointer = ui.input(|i| i.pointer.interact_pos());
    let opened_now = ui.input(|i| i.pointer.secondary_clicked());
    // A click on something in front of the page, such as the pencil case, is that thing's, as the
    // ink layer judges it: the page answers only where nothing is laid over it.
    let in_front = |p: egui::Pos2| ui.ctx().layer_id_at(p).is_some_and(|l| l.order >= egui::Order::Foreground);
    if !ink
        && opened_now
        && let Some(at) = pointer.filter(|p| body.contains(*p) && !in_front(*p))
    {
        log::debug!("context menu: right-clicked at {:?}", at);
        let touch = touch_released(ui);
        ui.data_mut(|d| {
            d.insert_temp(id(), egui::Rect::from_pos(at));
            d.insert_temp(touch_menu_id(), touch);
        });
    }
    // From the keyboard: the words with the caret have it. The menu opens under the line the
    // caret is on, where the words are, not wherever the pointer was left.
    // `read_response` is only asked on the frame the key is down: on another frame it would let go
    // of the keyboard after a click on the ribbon, as a widget drawn again would.
    if state(ui).is_none()
        && floating::menu_keys_down(ui.ctx())
        && let Some((focused, rect)) =
            ui.ctx().memory(|m| m.focused()).and_then(|f| ui.ctx().read_response(f).map(|r| (f, r.rect))).filter(|(_, r)| body.intersects(*r))
        && floating::menu_keys_pressed(ui.ctx())
    {
        let line = egui::Rect::from_min_max(rect.min, egui::pos2(rect.max.x, rect.min.y + rect.height().min(22.0)));
        ui.data_mut(|d| {
            d.insert_temp(id(), line);
            d.insert_temp(return_id(), focused);
        });
        floating::focus_first_row(ui.ctx(), id());
    }
    let Some(at) = state(ui) else { return };
    let target_id = id().with("target");
    if ink || opened_now || cells.is_some() || ui.data(|d| d.get_temp::<Target>(target_id)).is_none() {
        let target = if ink { Target::Ink } else { cells.map_or(Target::Page, Target::Cells) };
        ui.data_mut(|d| d.insert_temp(target_id, target));
    }
    let target = ui.data(|d| d.get_temp::<Target>(target_id)).unwrap_or_default();

    let mut picked = false;
    // Where the further menus are, so that a click in one is not a click away from the menu.
    let mut further = Vec::new();
    let Some(menu) = floating::point_menu(ui.ctx(), id(), at, |ui| {
        if matches!(target, Target::Ink) {
            use notecraft_ink::pick::Turn;
            let heading = format!("{} - {}", crate::tl_id!("ui.draw"), crate::tl_id!("ui.selection"));
            floating::menu_heading(ui, &heading, t);
            for (label, turn) in [
                (crate::tl_id!("ui.rotate_right_90"), Turn::Right),
                (crate::tl_id!("ui.rotate_left_90"), Turn::Left),
                (crate::tl_id!("ui.flip_horizontal"), Turn::FlipHorizontal),
                (crate::tl_id!("ui.flip_vertical"), Turn::FlipVertical),
            ] {
                if floating::menu_row_if(ui, !locked, None, label, t).clicked() {
                    acts.push(Act::TurnInk(turn));
                    picked = true;
                }
            }
            floating::menu_separator(ui, t);
            if floating::menu_row_if(ui, !locked, None, crate::tl_id!("ui.ink_to_text"), t).clicked() {
                acts.push(Act::InkToText);
                picked = true;
            }
            return;
        }
        if let Target::Cells(((r, c), (end_row, end_col))) = target {
            use crate::pageedit::TableEdit;
            let name = format!("{}  {},{} - {},{}", crate::tl_id!("ui.table_3"), r + 1, c + 1, end_row + 1, end_col + 1);
            floating::menu_heading(ui, &name, t);
            for (label, command) in [
                (crate::tl_id!("ui.insert_row_below_2"), TableEdit::InsertRow(false)),
                (crate::tl_id!("ui.insert_column_right_2"), TableEdit::InsertColumn(false)),
            ] {
                if floating::menu_row_if(ui, !locked, None, &one_line(label), t).clicked() {
                    acts.push(Act::Table(command));
                    picked = true;
                }
            }
            if !locked {
                picked |= submenu(ui, Some(Glyph::Icon(Icon::Table)), crate::tl_id!("ui.table_3"), t, &mut further, |ui, further| {
                    table_rows(ui, acts, cells_now, t, further)
                });
            }
            floating::menu_separator(ui, t);
        }
        floating::menu_heading(ui, crate::tl_id!("ui.this_page"), t);
        // Opened over the date and time below the title: changing or hiding them comes first, as
        // OneNote's calendar and clock beside them do (issue #541).
        if !locked && let Some((block, _)) = crate::pageedit::stamp_place(ui.ctx()).filter(|(_, stamp)| stamp.intersects(at.expand(1.0))) {
            if floating::menu_row(ui, Some(Glyph::Icon(Icon::Calendar)), crate::tl_id!("ui.change_page_date"), t).clicked() {
                acts.push(Act::EditPageStamp(block));
                picked = true;
            }
            floating::menu_separator(ui, t);
        }
        // Over a word spelt wrong, while the spelling pane is open (issue #276): what it may have
        // been meant to be first, then Ignore and Add to Dictionary, as Word and OneNote put them.
        if !locked && let Some(menu) = spelling {
            let (block, cell, start, end) = menu.place;
            if menu.suggestions.is_empty() {
                floating::menu_row_if(ui, false, None, crate::tl_id!("ui.spelling_no_suggestions"), t);
            }
            for with in &menu.suggestions {
                if floating::menu_row(ui, None, with, t).clicked() {
                    acts.push(Act::SpellingChange { block, cell, start, end, with: with.clone() });
                    picked = true;
                }
            }
            if floating::menu_row(ui, Some(Glyph::Icon(Icon::Spelling)), crate::tl_id!("ui.spelling_ignore"), t).clicked() {
                acts.push(Act::SpellingIgnore(menu.word.clone()));
                picked = true;
            }
            if floating::menu_row(ui, None, crate::tl_id!("ui.spelling_add"), t).clicked() {
                acts.push(Act::SpellingAdd(menu.word.clone()));
                picked = true;
            }
            floating::menu_separator(ui, t);
        }
        // A locked page's menu offers only Unlock for now (issue #441).
        if !locked {
            if sortable && matches!(target, Target::Page) {
                for (descending, label) in [(false, crate::tl_id!("ui.sort_ascending_2")), (true, crate::tl_id!("ui.sort_descending_2"))] {
                    if floating::menu_row(ui, Some(Glyph::Icon(Icon::ListNumber)), &label.replace('\n', " "), t).clicked() {
                        acts.push(Act::SortLines(descending));
                        picked = true;
                    }
                }
                floating::menu_separator(ui, t);
            }
            // In a cell the Table submenu is in its place: a table goes in from a line, not from a cell.
            picked |= items_with(ui, acts, true, t, true, matches!(target, Target::Page));
            if !backgrounds.is_empty() {
                floating::menu_separator(ui, t);
                for &(block, name) in backgrounds {
                    let label = crate::i18n::format_message_id("ui.make_background_editable", &[("name", name)]);
                    if floating::menu_row(ui, Some(Glyph::Icon(Icon::Picture)), &label, t).clicked() {
                        acts.push(Act::SetPictureBackground(block));
                        picked = true;
                    }
                }
            }
        }
        // A link to the paragraph the menu was opened over, as OneNote's (issue #530). Copying
        // is not an edit, so a locked page offers it too.
        if let Some(block) = crate::pageedit::block_at(ui.ctx(), at.center()) {
            floating::menu_separator(ui, t);
            if floating::menu_row(ui, Some(Glyph::Icon(Icon::Link)), crate::tl_id!("ui.copy_link_to_paragraph"), t).clicked() {
                acts.push(Act::CopyParagraphLink(block));
                picked = true;
            }
        }
        // The page's lock, as the navigator's menus offer it (issue #441).
        let (label, icon) =
            if locked { (crate::tl_id!("ui.unlock_read_only"), Icon::Unlock) } else { (crate::tl_id!("ui.lock_read_only"), Icon::Lock) };
        floating::menu_separator(ui, t);
        if floating::menu_row(ui, Some(Glyph::Icon(icon)), label, t).clicked() {
            acts.push(Act::SetReadOnly(!locked));
            picked = true;
        }
    }) else {
        return;
    };
    let area = menu.response;
    // Touch users get formatting when they select text. Mouse and keyboard users also have
    // the existing mini toolbar on the context menu.
    let touch = ui.data(|d| d.get_temp::<bool>(touch_menu_id())).unwrap_or(false);
    let bar = (!touch && !locked && !matches!(target, Target::Ink)).then(|| text_bar(ui, id().with("bar"), area.rect, None, t, acts));
    picked |= bar.as_ref().is_some_and(|bar| bar.picked);

    let away = |p: egui::Pos2| {
        !area.rect.contains(p) && !further.iter().any(|menu: &egui::Rect| menu.contains(p)) && !bar.as_ref().is_some_and(|bar| bar.contains(p))
    };
    let out = ui.input(|i| i.pointer.any_click()) && !opened_now && pointer.is_some_and(away);
    let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape));
    if picked || out || escaped {
        close(ui.ctx(), out);
    }
}

/// A ribbon label, which may be on two lines, as the one line a menu row has.
fn one_line(label: &str) -> String {
    label.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A row that opens a further menu of rows. Where that menu is drawn goes into `further`. True when
/// one of its rows was picked.
fn submenu(
    ui: &mut Ui,
    glyph: Option<Glyph>,
    label: &str,
    t: &Tokens,
    further: &mut Vec<egui::Rect>,
    add: impl FnOnce(&mut Ui, &mut Vec<egui::Rect>) -> bool,
) -> bool {
    floating::menu_submenu_row(ui, glyph, label, t, |ui| {
        ui.set_width(SUBMENU_W);
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        let picked = add(ui, further);
        further.push(ui.min_rect().expand2(ui.style().spacing.menu_margin.sum()));
        picked
    })
    .unwrap_or_default()
}

/// How wide a further menu is: narrower than the first, as up to three are open side by side.
const SUBMENU_W: f32 = 196.0;

/// The Table submenu, on a right click in a cell (issue #1355): what the ribbon's Table tab does to
/// the picked cells, in its groups and by its names. True when one was picked.
fn table_rows(ui: &mut Ui, acts: &mut Vec<Act>, now: Option<CellsNow>, t: &Tokens, further: &mut Vec<egui::Rect>) -> bool {
    use crate::pageedit::{TableEdit as E, TableSpan as S};
    use notecraft_model::tablecols::Align;
    let rows = |ui: &mut Ui, acts: &mut Vec<Act>, rows: Vec<(&str, Act)>| {
        let mut picked = false;
        for (label, act) in rows {
            if floating::menu_row(ui, None, &one_line(label), t).clicked() {
                acts.push(act);
                picked = true;
            }
        }
        picked
    };
    let mut picked = submenu(ui, None, crate::tl_id!("ui.insert"), t, further, |ui, _| {
        rows(
            ui,
            acts,
            vec![
                (crate::tl_id!("ui.insert_row_above_2"), Act::Table(E::InsertRow(true))),
                (crate::tl_id!("ui.insert_row_below_2"), Act::Table(E::InsertRow(false))),
                (crate::tl_id!("ui.insert_column_left_2"), Act::Table(E::InsertColumn(true))),
                (crate::tl_id!("ui.insert_column_right_2"), Act::Table(E::InsertColumn(false))),
            ],
        )
    });
    picked |= submenu(ui, None, crate::tl_id!("ui.table_select"), t, further, |ui, _| {
        rows(
            ui,
            acts,
            vec![
                (crate::tl_id!("ui.select_table_2"), Act::TableSelect(S::Whole)),
                (crate::tl_id!("ui.select_rows_2"), Act::TableSelect(S::Row)),
                (crate::tl_id!("ui.select_columns_2"), Act::TableSelect(S::Column)),
            ],
        )
    });
    picked |= submenu(ui, None, crate::tl_id!("ui.table_delete"), t, further, |ui, _| {
        rows(
            ui,
            acts,
            vec![
                (crate::tl_id!("ui.delete_rows_2"), Act::Table(E::DeleteRow)),
                (crate::tl_id!("ui.delete_columns_2"), Act::Table(E::DeleteColumn)),
                (crate::tl_id!("ui.delete_table_2"), Act::DeleteTable),
            ],
        )
    });
    picked |= submenu(ui, None, crate::tl_id!("ui.table_properties"), t, further, |ui, _| {
        let borders = now.is_none_or(|now| now.borders);
        let label = if borders { crate::tl_id!("ui.table_hide_borders") } else { crate::tl_id!("ui.table_show_borders") };
        let mut picked = rows(ui, acts, vec![(label, Act::TableBorders(!borders))]);
        floating::menu_separator(ui, t);
        for (align, label) in [
            (Align::Left, crate::tl_id!("ui.table_align_left")),
            (Align::Center, crate::tl_id!("ui.table_align_center")),
            (Align::Right, crate::tl_id!("ui.table_align_right")),
        ] {
            if floating::menu_check_row(ui, now.is_some_and(|now| now.align == Some(align)), &one_line(label), t).clicked() {
                acts.push(Act::TableAlign(align));
                picked = true;
            }
        }
        picked
    });
    floating::menu_separator(ui, t);
    for (can, label, act) in [
        (now.is_some_and(|now| now.can_merge), crate::tl_id!("ui.merge_cells"), Act::MergeCells),
        (now.is_some_and(|now| now.can_split), crate::tl_id!("ui.split_cells"), Act::SplitCells),
    ] {
        if floating::menu_row_if(ui, can, None, &one_line(label), t).clicked() {
            acts.push(act);
            picked = true;
        }
    }
    picked
}

/// The page's menu entries: what a right click on the page offers, each with its picture.
/// `clipboard` puts Paste, Cut and Copy first; a container's menu has its own Cut and Copy for
/// the whole box, so it asks for the rest only. True when one was picked.
pub fn items(ui: &mut Ui, acts: &mut Vec<Act>, clipboard: bool, t: &Tokens) -> bool {
    items_with(ui, acts, clipboard, t, true, true)
}

/// [`items`], with the edit entries greyed out when `edits` is false (a locked page). Copy is not
/// an edit, so it stays enabled either way. `table` offers a new table.
pub fn items_with(ui: &mut Ui, acts: &mut Vec<Act>, clipboard: bool, t: &Tokens, edits: bool, table: bool) -> bool {
    let mut picked = false;
    let mut item = |ui: &mut Ui, glyph: Glyph, label: &str, act: Act, edit: bool| {
        let enabled = !edit || edits;
        if floating::menu_row_if(ui, enabled, Some(glyph), label, t).clicked() && enabled {
            acts.push(act);
            picked = true;
        }
    };
    item(ui, Glyph::Mark(Mark::Paste), "Paste", Act::Paste, true);
    if clipboard {
        item(ui, Glyph::Mark(Mark::Cut), "Cut", Act::Clipboard("cut"), true);
        item(ui, Glyph::Mark(Mark::Copy), "Copy", Act::Clipboard("copy"), false);
    }
    floating::menu_separator(ui, t);
    if table {
        item(ui, Glyph::Icon(Icon::Table), "Table", Act::Insert("table"), true);
    }
    item(ui, Glyph::Icon(Icon::Link), "Link", Act::Insert("link"), true);
    item(ui, Glyph::Icon(Icon::Equation), "Equation", Act::Insert("equation"), true);
    item(ui, Glyph::Icon(Icon::Calendar), crate::tl_id!("ui.page_menu_date_and_time"), Act::Insert("datetime"), true);
    floating::menu_separator(ui, t);
    item(ui, Glyph::Icon(Icon::Picture), "Picture from a file", Act::AddPicture, true);
    item(ui, Glyph::Icon(Icon::Attach), crate::tl_id!("ui.page_menu_attach_a_file"), Act::AddFile, true);
    picked
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable as _;

    #[test]
    fn touch_selection_only_accepts_supported_text() {
        let prose = Block::Paragraph(Vec::new(), Vec::new());
        let code = Block::Code { lang: "rust".into(), text: "abc".into(), emoji: Vec::new() };
        let caret = Caret { block: 0, text: "abc".into(), focus: true, selection: (0, 2), place: None, cell: None, span: None, inline: None };
        let collapsed = Across { from: (0, 1), to: (0, 1) };
        let across = Across { from: (0, 1), to: (1, 2) };
        assert_eq!(touch_selection(std::slice::from_ref(&prose), Some(&caret), Some(collapsed)), Some(TouchSelection::SingleBlock));
        assert_eq!(touch_selection(std::slice::from_ref(&prose), None, Some(collapsed)), None);
        assert_eq!(touch_selection(std::slice::from_ref(&code), Some(&caret), None), None);
        assert_eq!(touch_selection(&[prose.clone(), code], Some(&caret), Some(across)), None);
        assert_eq!(touch_selection(&[prose.clone(), prose], Some(&caret), Some(across)), Some(TouchSelection::Spanning));
    }

    #[test]
    fn touch_toolbar_hides_single_block_actions_across_paragraphs() {
        for (selection, has_block) in [(None, true), (Some(TouchSelection::SingleBlock), true), (Some(TouchSelection::Spanning), false)] {
            let bar = text_bar_model(floating::FontBoxes::default(), selection);
            assert!(bar.fonts.is_some());
            let buttons: Vec<_> = bar.rows.iter().flatten().collect();
            assert_eq!(buttons.iter().any(|button| matches!(button.act, Act::Block("bullet"))), has_block);
            assert_eq!(buttons.iter().any(|button| matches!(button.act, Act::Tag(_))), has_block);
            assert!(buttons.iter().any(|button| matches!(button.act, Act::Mark("bold"))));
        }
    }

    #[test]
    fn page_menu_localizes_date_and_attachment_actions() {
        let (language, date, file) = ("de", "Datum und Uhrzeit", "Datei anh\u{e4}ngen");
        crate::i18n::set_current(language);
        let theme = crate::theme::Theme::DEFAULT.tokens();
        let mut harness = egui_kittest::Harness::builder().with_accessibility_check(false).build_ui(move |ui| {
            items_with(ui, &mut Vec::new(), false, &theme, true, true);
        });
        harness.run();
        assert!(harness.query_by_label(date).is_some(), "{language}: missing {date}");
        assert!(harness.query_by_label(file).is_some(), "{language}: missing {file}");
    }
}
