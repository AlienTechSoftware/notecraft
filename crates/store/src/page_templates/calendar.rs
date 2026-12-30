//! Calendar pages: the words of a monthly or yearly calendar, made for the month a page is
//! created in, and the widths its tables are drawn at. The dates come from
//! `notecraft_model::calendar`.

use crate::error::Result;
use crate::tree::page_file;
use notecraft_model::tablecols::{Align, Widths};
use notecraft_model::{Container, NodeColor, calendar};
use std::path::Path;

/// The calendar cards in the gallery. Each is one kind of calendar and the layout it starts
/// with; the options a page is made with can change the layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Card {
    pub id: &'static str,
    /// Twelve months, rather than one month and the next.
    pub yearly: bool,
    pub layout: Layout,
    /// The months are grouped in quarters, each under its own heading.
    pub quarters: bool,
    /// The month the year starts in: 1 for a calendar year, 7 for a fiscal year from July.
    pub first_month: u32,
}

pub const CARDS: [Card; 6] = [
    Card { id: "monthly-calendar", yearly: false, layout: Layout::Stacked, quarters: false, first_month: 1 },
    Card { id: "monthly-notes", yearly: false, layout: Layout::Side, quarters: false, first_month: 1 },
    Card { id: "yearly-calendar", yearly: true, layout: Layout::Stacked, quarters: false, first_month: 1 },
    Card { id: "yearly-grid", yearly: true, layout: Layout::Side, quarters: false, first_month: 1 },
    Card { id: "quarterly-calendar", yearly: true, layout: Layout::Side, quarters: true, first_month: 1 },
    Card { id: "fiscal-year", yearly: true, layout: Layout::Side, quarters: true, first_month: 7 },
];

/// The calendar card a built-in template id names, if it is one.
pub fn card(id: &str) -> Option<Card> {
    CARDS.into_iter().find(|c| c.id == id)
}

/// What a calendar card draws in the gallery: a month of days and room for notes.
pub(super) const MONTH_CARD: &str = "| Sun | Mon | Tue | Wed | Thu | Fri | Sat |\n| --- | --- | --- | --- | --- | --- | --- |\n|  |  | 1 | 2 | 3 | 4 | 5 |\n| 6 | 7 | 8 | 9 | 10 | 11 | 12 |\n| 13 | 14 | 15 | 16 | 17 | 18 | 19 |\n| 20 | 21 | 22 | 23 | 24 | 25 | 26 |\n| 27 | 28 | 29 | 30 | 31 |  |  |\n\n## Notes\n";
/// What a year card draws: a title and small months.
pub(super) const YEAR_CARD: &str = "### Year\n\n| S | M | T | W | T | F | S |\n| --- | --- | --- | --- | --- | --- | --- |\n| 1 | 2 | 3 | 4 | 5 | 6 | 7 |\n\n| S | M | T | W | T | F | S |\n| --- | --- | --- | --- | --- | --- | --- |\n| 1 | 2 | 3 | 4 | 5 | 6 | 7 |\n\n| S | M | T | W | T | F | S |\n| --- | --- | --- | --- | --- | --- | --- |\n| 1 | 2 | 3 | 4 | 5 | 6 | 7 |\n\n## Notes\n";
/// What a quarters card draws: quarter headings over small months.
pub(super) const QUARTER_CARD: &str = "### Year\n\n### Q1\n\n| S | M | T | W | T | F | S |\n| --- | --- | --- | --- | --- | --- | --- |\n| 1 | 2 | 3 | 4 | 5 | 6 | 7 |\n\n### Q2\n\n| S | M | T | W | T | F | S |\n| --- | --- | --- | --- | --- | --- | --- |\n| 1 | 2 | 3 | 4 | 5 | 6 | 7 |\n\n## Notes\n";

/// One part of a calendar page, in reading order. The words and the boxes are both made from
/// the same parts, so they always agree.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    /// The year's title: one heading.
    Title(String),
    /// A quarter's heading.
    Quarter(String),
    /// A heading and the month's table under it.
    Month { year: i64, month: u32, heading: String, large: bool },
    /// The heading notes are written under.
    Notes,
}

impl Part {
    fn blocks(&self) -> usize {
        match self {
            Part::Month { .. } => 2,
            Part::Notes => 2,
            Part::Title(_) | Part::Quarter(_) => 1,
        }
    }
}

/// The parts of a calendar page made from `card` with `options`.
fn plan(card: Card, options: &Options, names: &Names) -> Vec<Part> {
    let month_name = |m: u32| names.months[month_index(m)].as_str();
    let mut parts = Vec::new();
    if !card.yearly {
        let (next_year, next) = calendar::next_month(options.year, options.month);
        parts.push(Part::Month {
            year: options.year,
            month: options.month,
            heading: format!("## {} {}", month_name(options.month), options.year),
            large: true,
        });
        parts.push(Part::Month { year: next_year, month: next, heading: format!("### {} {next_year}", month_name(next)), large: false });
    } else {
        let first = options.first_month.unwrap_or(card.first_month).clamp(1, 12);
        // The year the chosen month falls in: a fiscal year from July holds March in its second half.
        let start = if options.month >= first { options.year } else { options.year - 1 };
        let fiscal = first != 1;
        let years = format!("{start}-{:02}", (start + 1).rem_euclid(100));
        parts.push(Part::Title(if fiscal { format!("## {}", names.fiscal_year.replace("{years}", &years)) } else { format!("## {start}") }));
        let (mut year, mut month) = (start, first);
        let level = if card.quarters { "####" } else { "###" };
        for n in 0..12 {
            if card.quarters && n % 3 == 0 {
                let (end_year, end) = (0..2).fold((year, month), |(y, m), _| calendar::next_month(y, m));
                let _ = end_year;
                let quarter =
                    names.quarter.replace("{n}", &(n / 3 + 1).to_string()).replace("{from}", month_name(month)).replace("{to}", month_name(end));
                parts.push(Part::Quarter(format!("### {quarter}")));
            }
            let heading = if fiscal { format!("{level} {} {year}", month_name(month)) } else { format!("{level} {}", month_name(month)) };
            parts.push(Part::Month { year, month, heading, large: false });
            (year, month) = calendar::next_month(year, month);
        }
    }
    parts.push(Part::Notes);
    parts
}

/// The words of a new calendar page made from the card `id` with `options`. `None` for a
/// template that is not a calendar.
pub fn calendar_body(id: &str, options: &Options) -> Option<String> {
    calendar_body_in(id, options, &Names::default())
}

/// [`calendar_body`] in the words of `names`.
pub fn calendar_body_in(id: &str, options: &Options, names: &Names) -> Option<String> {
    let card = card(id)?;
    let short = card.yearly && options.layout.unwrap_or(card.layout) == Layout::Side;
    Some(words(&plan(card, options, names), short, options, names))
}

/// The Markdown of `parts`, with the short weekday names when the months stand three across.
fn words(parts: &[Part], short: bool, options: &Options, names: &Names) -> String {
    let mut out = String::new();
    for part in parts.iter().cloned() {
        match part {
            Part::Title(text) | Part::Quarter(text) => out.push_str(&format!("{text}\n\n")),
            Part::Month { year, month, heading, .. } => out.push_str(&format!(
                "{heading}\n\n{}\n",
                month_table(year, month, options.week_start, if short { &names.short_weekdays } else { &names.weekdays })
            )),
            Part::Notes => {
                // A hint to write over; a side-by-side page rules their box and gives it room.
                out.push_str(&format!("## {}\n\n*{}*\n", names.notes, names.notes_hint));
            }
        }
    }
    out
}

/// What Insert puts into the page being written (owner, 2026-12-29): a month, or a year.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Insert {
    /// The month of `options`, under its heading.
    Month,
    /// The year that starts in `options.year`, in `first_month` (January when unset): its title
    /// and twelve small months under it.
    Year,
}

/// The parts Insert puts in a page: those of the page templates, without their notes.
fn insert_plan(kind: Insert, options: &Options, names: &Names) -> Vec<Part> {
    match kind {
        Insert::Month => vec![Part::Month {
            year: options.year,
            month: options.month,
            heading: format!("### {} {}", names.months[month_index(options.month)], options.year),
            large: true,
        }],
        Insert::Year => {
            let card = Card { id: "insert-year", yearly: true, layout: Layout::Stacked, quarters: false, first_month: 1 };
            let first = options.first_month.unwrap_or(1).clamp(1, 12);
            // The year chosen is the one the calendar starts in.
            let mut parts = plan(card, &Options { month: first, first_month: Some(first), ..*options }, names);
            parts.retain(|p| !matches!(p, Part::Notes));
            parts
        }
    }
}

/// The Markdown Insert puts at the caret for `kind`.
pub fn insert_words(kind: Insert, options: &Options, names: &Names) -> String {
    words(&insert_plan(kind, options, names), false, options, names)
}

/// Puts the calendar Insert makes for `kind` into the page after block `after`, at its end when
/// `None`, in the words of `names`. The widths and justification kept against the blocks after
/// it move down with them, and a page in boxes counts the new blocks in the box they follow.
/// Returns the first block the calendar took.
pub fn insert_into(page: &Path, after: Option<usize>, kind: Insert, options: &Options, names: &Names) -> Result<usize> {
    use crate::error::StoreError;
    let (format, file) = page_file(page).ok_or_else(|| StoreError::NotFound(format!("{} is not a page", page.display())))?;
    let text = std::fs::read_to_string(&file).map_err(|e| StoreError::io("read", &file, e))?;
    let body = crate::page::body_of(format, &text);
    if format == notecraft_model::PageFormat::Html && notecraft_formats::html::unsupported_tag(&body).is_some() {
        return Err(StoreError::invalid("this page has markup the block editor would lose, so a calendar cannot be put into it"));
    }
    let (mut blocks, boxes) = notecraft_formats::boxes::read(format, &body);
    // An older page keeps its boxes on a line of its own; they are written into its text now,
    // which drops that line, so the new blocks are counted in them either way.
    let mut boxes = match boxes {
        Some(boxes) => Some(boxes),
        None => Some(crate::page::containers(page)?).filter(|b| !b.is_empty()),
    };
    let at = after.map_or(blocks.len(), |b| b.saturating_add(1)).min(blocks.len());
    let new = notecraft_formats::markdown::parse(&insert_words(kind, options, names));
    let count = new.len();
    blocks.splice(at..at, new);
    if let Some(boxes) = boxes.as_mut().filter(|b| !b.is_empty()) {
        let owner = if at == 0 { Some(0) } else { notecraft_model::container::place(boxes, at - 1).map(|(i, _)| i) };
        if let Some(i) = owner {
            boxes[i].blocks += count;
        }
    }
    let (mut widths, mut justified) = (crate::page::table_columns(page)?, crate::page::justified(page)?);
    for offset in 0..count {
        widths.insert_block(at + offset);
        justified.insert_block(at + offset);
    }
    insert_layout(kind, options, at, &mut widths);
    // One save, refused if the page changed since it was read, so the words and the layout that
    // goes with them land together or not at all.
    let new_body = notecraft_formats::boxes::write(format, &blocks, boxes.as_deref());
    crate::page::save_body_with_layout(page, &new_body, Some(&body), None, Some(&widths), Some(&justified))?;
    Ok(at)
}

/// The widths and colours of the tables Insert puts in, its first block at `at`, set in `widths`.
pub fn insert_layout(kind: Insert, options: &Options, at: usize, widths: &mut Widths) {
    let parts = insert_plan(kind, options, &Names::default());
    // Compact, as the smaller months of a calendar page are: a calendar put among other words
    // should not take the page's width (owner, 2026-12-29).
    lay_out(&parts, options, at, |_| SMALL_DAY, widths);
}

/// The words a calendar page is written in: its month and weekday names, its notes heading and
/// hint, and how a fiscal year and a quarter are named (`{years}`, and `{n}`, `{from}`, `{to}`).
/// The window gives them in the interface's language; English is the default.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Names {
    pub months: [String; 12],
    /// Over a month's days.
    pub weekdays: [String; 7],
    /// Over a month set three across, where a longer name does not fit its column.
    pub short_weekdays: [String; 7],
    pub notes: String,
    pub notes_hint: String,
    pub fiscal_year: String,
    pub quarter: String,
}

impl Default for Names {
    fn default() -> Names {
        let words = |list: [&str; 7]| list.map(str::to_string);
        Names {
            months: ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"]
                .map(str::to_string),
            weekdays: words(["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]),
            short_weekdays: words(SHORT_WEEKDAYS),
            notes: "Notes".to_string(),
            notes_hint: "Write your notes here".to_string(),
            fiscal_year: "Fiscal year {years}".to_string(),
            quarter: "Q{n}: {from} to {to}".to_string(),
        }
    }
}
/// The same, for months set three across, where a three-letter day does not fit its column.
const SHORT_WEEKDAYS: [&str; 7] = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];

fn month_index(month: u32) -> usize {
    (month.clamp(1, 12) - 1) as usize
}

/// One month as a Markdown table: the weekdays, then a row a week, blank outside the month.
fn month_table(year: i64, month: u32, week_start: u32, names: &[String; 7]) -> String {
    let row = |cells: Vec<String>| format!("| {} |\n", cells.join(" | "));
    let order = calendar::weekday_order(week_start);
    let mut out = row(order.iter().map(|d| names[*d as usize].clone()).collect());
    out.push_str(&row(vec!["---".to_string(); 7]));
    for week in calendar::month_weeks(year, month, week_start) {
        out.push_str(&row(week.iter().map(|d| d.map(|d| d.to_string()).unwrap_or_default()).collect()));
    }
    out
}

/// How tall a side-by-side page's ruled notes box is drawn at least, beside a month and under a
/// year, so it has room to write before anything is in it.
const NOTES_HEIGHT_MONTH: f32 = 420.0;
const NOTES_HEIGHT_YEAR: f32 = 220.0;
/// The paper behind a side-by-side page's notes.
const NOTES_PAPER: &str = "college";

/// How wide a day is drawn in the month a calendar page is for, and in the smaller ones.
const LARGE_DAY: f32 = 90.0;
const SMALL_DAY: f32 = 48.0;
/// A day in a year set three months across, narrow enough for the three to fit a page.
const GRID_DAY: f32 = 40.0;

/// The page's blocks, the way its boxes and table layout count them.
fn page_blocks(page: &Path) -> Vec<notecraft_formats::Block> {
    let Some((format, file)) = page_file(page) else { return Vec::new() };
    let Ok(text) = std::fs::read_to_string(&file) else { return Vec::new() };
    notecraft_formats::boxes::read(format, &crate::page::body_of(format, &text)).0
}

/// Where the page's tables are among its blocks.
#[cfg(test)]
fn table_blocks(page: &Path) -> Vec<usize> {
    page_blocks(page).iter().enumerate().filter(|(_, b)| matches!(b, notecraft_formats::Block::Table { .. })).map(|(i, _)| i).collect()
}

/// How a calendar page is coloured. The colours are the named ones a page can carry, so each
/// one is drawn in step with the theme, light or dark.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    #[default]
    Classic,
    Meadow,
    Sunset,
    Berry,
    Plain,
}

impl Style {
    pub const ALL: [Style; 5] = [Style::Classic, Style::Meadow, Style::Sunset, Style::Berry, Style::Plain];

    pub fn id(self) -> &'static str {
        match self {
            Style::Classic => "classic",
            Style::Meadow => "meadow",
            Style::Sunset => "sunset",
            Style::Berry => "berry",
            Style::Plain => "plain",
        }
    }

    pub fn parse(text: &str) -> Option<Style> {
        let want = text.trim().to_ascii_lowercase();
        Style::ALL.into_iter().find(|s| s.id() == want)
    }

    /// The colours of the weekday row, the weekend and today, or none for a plain calendar.
    pub fn colours(self) -> Option<(NodeColor, NodeColor, NodeColor)> {
        match self {
            Style::Classic => Some((NodeColor::Blue, NodeColor::Gray, NodeColor::Yellow)),
            Style::Meadow => Some((NodeColor::Green, NodeColor::Teal, NodeColor::Yellow)),
            Style::Sunset => Some((NodeColor::Orange, NodeColor::Yellow, NodeColor::Red)),
            Style::Berry => Some((NodeColor::Magenta, NodeColor::Purple, NodeColor::Yellow)),
            Style::Plain => None,
        }
    }
}

/// Where a calendar page puts its months and its notes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    /// One column: the months, then the notes under them.
    #[default]
    Stacked,
    /// Boxes side by side: a month calendar beside its notes, or a year three months across.
    Side,
}

impl Layout {
    pub const ALL: [Layout; 2] = [Layout::Stacked, Layout::Side];

    pub fn id(self) -> &'static str {
        match self {
            Layout::Stacked => "stacked",
            Layout::Side => "side",
        }
    }

    pub fn parse(text: &str) -> Option<Layout> {
        let want = text.trim().to_ascii_lowercase();
        Layout::ALL.into_iter().find(|l| l.id() == want)
    }
}

/// How large a calendar's days are drawn: the usual size, or a little smaller or larger.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Size {
    Small,
    #[default]
    Medium,
    Large,
}

impl Size {
    pub const ALL: [Size; 3] = [Size::Small, Size::Medium, Size::Large];

    pub fn id(self) -> &'static str {
        match self {
            Size::Small => "small",
            Size::Medium => "medium",
            Size::Large => "large",
        }
    }

    pub fn parse(text: &str) -> Option<Size> {
        let want = text.trim().to_ascii_lowercase();
        Size::ALL.into_iter().find(|s| s.id() == want)
    }

    /// What the day columns are multiplied by.
    pub fn scale(self) -> f32 {
        match self {
            Size::Small => 0.8,
            Size::Medium => 1.0,
            Size::Large => 1.25,
        }
    }
}

/// What a calendar page is made for: its month, the day weeks start on, its colours and layout,
/// and the day to mark as today, if it is in one of the months shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub year: i64,
    pub month: u32,
    /// 0 is Sunday, 6 is Saturday.
    pub week_start: u32,
    pub style: Style,
    /// The card's own layout when `None`.
    pub layout: Option<Layout>,
    /// The month the year starts in, for a yearly calendar; the card's own when `None`.
    pub first_month: Option<u32>,
    pub today: Option<(i64, u32, u32)>,
    pub size: Size,
}

impl Options {
    /// This month, weeks from Sunday, the default colours, the card's layout, today marked.
    pub fn now() -> Options {
        let (year, month, day) = calendar::today();
        Options {
            year,
            month,
            week_start: 0,
            style: Style::default(),
            layout: None,
            first_month: None,
            today: Some((year, month, day)),
            size: Size::default(),
        }
    }
}

/// Lays out a new calendar page: its column widths, colours and boxes. The page holds the
/// words of [`calendar_body`] after whatever it started with, such as its date.
pub(super) fn arrange(page: &Path, id: &str, options: &Options) -> Result<()> {
    let Some(card) = card(id) else { return Ok(()) };
    // The parts' shape does not depend on the language, only their words do.
    let blocks: usize = plan(card, options, &Names::default()).iter().map(Part::blocks).sum();
    let before = page_blocks(page).len().saturating_sub(blocks);
    let Some((widths, boxes)) = calendar_layout(id, options, before) else { return Ok(()) };
    crate::page::set_table_columns(page, &widths)?;
    if let Some(boxes) = boxes {
        crate::page::set_containers(page, &boxes)?;
    }
    Ok(())
}

/// The column widths, colours and boxes of a calendar page whose words, as [`calendar_body_in`]
/// writes them in any language, come after `before` blocks of its own (such as its date line).
/// The boxes are `None` for a calendar in one column. `None` for a template that is not a calendar.
pub fn calendar_layout(id: &str, options: &Options, before: usize) -> Option<(Widths, Option<Vec<Container>>)> {
    let card = card(id)?;
    let parts = plan(card, options, &Names::default());
    let layout = options.layout.unwrap_or(card.layout);
    let mut widths = Widths::default();
    lay_out(
        &parts,
        options,
        before,
        // Beside its notes a month is drawn as compact as the next one.
        |large| {
            if large && layout != Layout::Side {
                LARGE_DAY
            } else if card.yearly && layout == Layout::Side {
                GRID_DAY
            } else {
                SMALL_DAY
            }
        },
        &mut widths,
    );
    let boxes = (layout == Layout::Side).then(|| side_boxes(card, &parts, before, options.size));
    Some((widths, boxes))
}

/// Sets the widths, alignment and colours of the months of `parts`, the first part at block
/// `before`; `base` is how wide a day of a month, large or not, is at the medium size.
fn lay_out(parts: &[Part], options: &Options, before: usize, base: impl Fn(bool) -> f32, widths: &mut Widths) {
    let order = calendar::weekday_order(options.week_start);
    let mut at = before;
    for part in parts {
        if let Part::Month { year, month, large, .. } = *part {
            let block = at + 1;
            let day = day_width(base(large), options.size);
            widths.set(block, 0, day, &[day; 7]);
            let weeks = calendar::month_weeks(year, month, options.week_start);
            let every: Vec<(usize, usize)> = (0..=weeks.len()).flat_map(|r| (0..7).map(move |c| (r, c))).collect();
            widths.set_align(block, &every, Some(Align::Center));
            if let Some((head, weekend, today)) = options.style.colours() {
                widths.set_shade(block, &(0..7).map(|c| (0, c)).collect::<Vec<_>>(), Some(head));
                let ends: Vec<(usize, usize)> =
                    (1..=weeks.len()).flat_map(|r| (0..7).filter(|&c| matches!(order[c], 0 | 6)).map(move |c| (r, c))).collect();
                widths.set_shade(block, &ends, Some(weekend));
                if let Some((_, _, d)) = options.today.filter(|&(y, m, _)| (y, m) == (year, month)) {
                    for (r, week) in weeks.iter().enumerate() {
                        if let Some(c) = week.iter().position(|&cell| cell == Some(d)) {
                            widths.set_shade(block, &[(r + 1, c)], Some(today));
                        }
                    }
                }
            }
        }
        at += part.blocks();
    }
}

/// How wide a day is drawn at `size`: scaled, but never narrower than a table column may be, so
/// the boxes a calendar's months sit in are as wide as their tables.
fn day_width(base: f32, size: Size) -> f32 {
    (base * size.scale()).max(notecraft_model::tablecols::MIN_WIDTH)
}

/// How far apart boxes are set, and how much room a title, a quarter heading and a row of
/// months take.
const GAP: f32 = 24.0;
const TITLE_HEIGHT: f32 = 90.0;
const QUARTER_HEIGHT: f32 = 44.0;
const MONTH_HEIGHT: f32 = 240.0;
/// How wide the notes box beside a month is.
const NOTES_WIDTH: f32 = 260.0;

/// The boxes of a side-by-side calendar page. The first box also holds the `before` blocks the
/// page started with.
fn side_boxes(card: Card, parts: &[Part], before: usize, size: Size) -> Vec<Container> {
    let table_width = |day: f32| 7.0 * day_width(day, size) + 16.0;
    let notes = Part::Notes.blocks();
    let height = if card.yearly { NOTES_HEIGHT_YEAR } else { NOTES_HEIGHT_MONTH };
    let ruled = |c: Container| Container { paper: Some(NOTES_PAPER), min_height: Some(height), ..c };
    if !card.yearly {
        let months: usize = parts.iter().filter(|p| !matches!(p, Part::Notes)).map(Part::blocks).sum();
        let width = table_width(SMALL_DAY);
        return vec![Container::new(0.0, 0.0, width, before + months), ruled(Container::new(width + GAP, 0.0, NOTES_WIDTH, notes))];
    }
    let month = table_width(GRID_DAY);
    let full = 3.0 * month + 2.0 * GAP;
    let mut boxes = Vec::new();
    let (mut y, mut col, mut first) = (0.0, 0usize, true);
    for part in parts {
        let extra = if first { before } else { 0 };
        first = false;
        match part {
            Part::Title(_) => {
                boxes.push(Container::new(0.0, 0.0, full, extra + 1));
                y = TITLE_HEIGHT;
            }
            Part::Quarter(_) => {
                if col != 0 {
                    (y, col) = (y + MONTH_HEIGHT, 0);
                }
                boxes.push(Container::new(0.0, y, full, extra + 1));
                y += QUARTER_HEIGHT;
            }
            Part::Month { .. } => {
                boxes.push(Container::new(col as f32 * (month + GAP), y, month, extra + 2));
                col += 1;
                if col == 3 {
                    (y, col) = (y + MONTH_HEIGHT, 0);
                }
            }
            Part::Notes => {
                if col != 0 {
                    y += MONTH_HEIGHT;
                }
                boxes.push(ruled(Container::new(0.0, y, full, extra + notes)));
            }
        }
    }
    boxes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page_templates::{find, new_page, new_page_with, tests::section};
    use crate::testing::TempDir;
    use notecraft_formats::markdown;
    use notecraft_model::PageFormat;

    /// The month tables of a calendar page: its notes are words on ruled paper, not a table.
    fn month_tables(page: &Path) -> Vec<usize> {
        table_blocks(page)
    }

    fn at(year: i64, month: u32, week_start: u32) -> Options {
        Options { year, month, week_start, style: Style::Plain, layout: None, first_month: None, today: None, size: Size::Medium }
    }

    #[test]
    fn a_monthly_calendar_shows_the_month_and_the_next_one() {
        let body = calendar_body("monthly-calendar", &at(2026, 12, 0)).expect("a calendar");
        let december = body.find("## December 2026").expect("the month");
        let january = body.find("January 2027").expect("the next month, across the new year");
        let notes = body.find("## Notes").expect("room to write");
        assert!(december < january && january < notes, "{body}");
        assert!(body.contains("| Sun | Mon | Tue | Wed | Thu | Fri | Sat |"), "{body}");
        // 1 December 2026 is a Tuesday.
        assert!(body.contains("|  |  | 1 | 2 | 3 | 4 | 5 |"), "{body}");
        assert!(body.contains("| 27 | 28 | 29 | 30 | 31 |  |  |"), "{body}");
        let monday = calendar_body("monthly-calendar", &at(2026, 12, 1)).expect("a calendar");
        assert!(monday.contains("| Mon | Tue | Wed | Thu | Fri | Sat | Sun |"), "{monday}");
        assert!(monday.contains("|  | 1 | 2 | 3 | 4 | 5 | 6 |"), "{monday}");
    }

    #[test]
    fn a_yearly_calendar_has_each_month_once() {
        let body = calendar_body("yearly-calendar", &at(2024, 7, 0)).expect("a calendar");
        let months = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
        let mut last = 0;
        for name in months {
            let at = body.find(&format!("### {name}")).unwrap_or_else(|| panic!("{name} in {body}"));
            assert_eq!(body.matches(&format!("### {name}")).count(), 1, "{name} once");
            assert!(at > last, "{name} in order");
            last = at;
        }
        assert!(body.starts_with("## 2024"), "{body}");
        assert!(body.contains("| 29 |"), "2024 is a leap year: {body}");
        assert_eq!(body.matches("| Sun | Mon |").count(), 12);
    }

    #[test]
    fn only_the_calendars_are_made_on_the_day() {
        assert_eq!(calendar_body("weekly-planner", &at(2026, 1, 0)), None);
        assert_eq!(calendar_body("to-do-list", &at(2026, 1, 0)), None);
    }

    #[test]
    fn a_calendar_page_holds_a_table_in_either_format() {
        for format in PageFormat::ALL {
            let t = TempDir::new("templates-calendar");
            let (root, sec, settings) = section(&t, format);
            for id in ["builtin:monthly-calendar", "builtin:yearly-calendar"] {
                let page = new_page(&find(&root, id).expect(id), &sec, &settings).expect("new page");
                let text = crate::page::load_page(&page).expect("load").body;
                let tables = match format {
                    PageFormat::Html => text.matches("<table").count(),
                    PageFormat::Cmgfm => markdown::parse(&text).iter().filter(|b| matches!(b, notecraft_formats::Block::Table { .. })).count(),
                };
                let want = if id.contains("monthly") { 2 } else { 12 };
                assert_eq!(tables, want, "{id} in {format:?}: {text}");
            }
        }
    }

    fn made(format: PageFormat, id: &str, options: Options) -> (TempDir, std::path::PathBuf) {
        let t = TempDir::new("templates-calendar-style");
        let (root, sec, settings) = section(&t, format);
        let template = find(&root, &format!("builtin:{id}")).expect(id);
        let page = new_page_with(&template, &sec, &settings, Some(&options)).expect("page");
        (t, page)
    }

    fn december(style: Style, layout: Layout, week_start: u32) -> Options {
        Options { year: 2026, month: 12, week_start, style, layout: Some(layout), first_month: None, today: Some((2026, 12, 29)), size: Size::Medium }
    }

    #[test]
    fn a_coloured_calendar_shades_the_weekdays_the_weekend_and_today() {
        for format in PageFormat::ALL {
            let (_t, page) = made(format, "monthly-calendar", december(Style::Sunset, Layout::Stacked, 0));
            let cols = crate::page::table_columns(&page).expect("layout");
            let tables = table_blocks(&page);
            let big = tables[0];
            for c in 0..7 {
                assert_eq!(cols.shade(big, (0, c)), Some(NodeColor::Orange), "{format:?}: weekday row, column {c}");
                assert_eq!(cols.align(big, (0, c)), Some(Align::Center));
            }
            // Weeks from Sunday: Sunday is column 0 and Saturday column 6.
            assert_eq!(cols.shade(big, (1, 0)), Some(NodeColor::Yellow), "{format:?}: a Sunday");
            assert_eq!(cols.shade(big, (1, 6)), Some(NodeColor::Yellow), "{format:?}: a Saturday");
            assert_eq!(cols.shade(big, (1, 3)), None, "{format:?}: a Wednesday is not shaded");
            // 29 December 2026 is the Tuesday in the fifth week.
            assert_eq!(cols.shade(big, (5, 2)), Some(NodeColor::Red), "{format:?}: today");
            assert_eq!(cols.align(big, (5, 2)), Some(Align::Center));
            // January is not this month, so no day in it is today.
            let small = tables[1];
            assert_eq!((1..=6).flat_map(|r| (0..7).map(move |c| (r, c))).filter(|&rc| cols.shade(small, rc) == Some(NodeColor::Red)).count(), 0);
        }
    }

    #[test]
    fn the_weekend_follows_the_week_start() {
        let (_t, page) = made(PageFormat::Cmgfm, "monthly-calendar", december(Style::Classic, Layout::Stacked, 1));
        let cols = crate::page::table_columns(&page).expect("layout");
        let big = table_blocks(&page)[0];
        // Weeks from Monday: Saturday is column 5 and Sunday column 6.
        assert_eq!(cols.shade(big, (2, 5)), Some(NodeColor::Gray));
        assert_eq!(cols.shade(big, (2, 6)), Some(NodeColor::Gray));
        assert_eq!(cols.shade(big, (2, 0)), None, "Monday");
    }

    #[test]
    fn a_plain_calendar_has_no_colour() {
        let (_t, page) = made(PageFormat::Html, "yearly-calendar", december(Style::Plain, Layout::Stacked, 0));
        let cols = crate::page::table_columns(&page).expect("layout");
        for block in table_blocks(&page) {
            assert!((0..=6).all(|r| (0..7).all(|c| cols.shade(block, (r, c)).is_none())), "block {block}");
        }
    }

    #[test]
    fn side_by_side_puts_the_notes_beside_the_month() {
        for format in PageFormat::ALL {
            let (_t, page) = made(format, "monthly-calendar", december(Style::Classic, Layout::Side, 0));
            let boxes = crate::page::containers(&page).expect("boxes");
            assert_eq!(boxes.len(), 2, "{format:?}: {boxes:?}");
            assert!(boxes[1].x >= boxes[0].x + boxes[0].width, "{format:?}: the notes are to the right: {boxes:?}");
            assert_eq!(boxes[0].y, boxes[1].y, "{format:?}: side by side");
            let text = crate::page::load_page(&page).expect("load").body;
            assert!(text.contains("Notes"), "{format:?}: nothing lost");
            assert_eq!(month_tables(&page).len(), 2, "{format:?}: both months are still tables");
        }
    }

    #[test]
    fn side_by_side_sets_a_year_three_months_across() {
        for format in PageFormat::ALL {
            let (_t, page) = made(format, "yearly-calendar", december(Style::Meadow, Layout::Side, 0));
            let boxes = crate::page::containers(&page).expect("boxes");
            assert_eq!(boxes.len(), 14, "{format:?}: the title, twelve months and the notes");
            let months = &boxes[1..13];
            for row in months.chunks(3) {
                assert!(row.iter().all(|b| b.y == row[0].y), "{format:?}: three months in a row");
                assert!(row[0].x < row[1].x && row[1].x < row[2].x, "{format:?}: left to right");
            }
            assert!(boxes[13].y > months[11].y, "{format:?}: the notes come after the months");
            assert_eq!(month_tables(&page).len(), 12, "{format:?}");
        }
    }

    #[test]
    fn every_card_is_a_calendar_template_in_the_calendars_category() {
        for card in CARDS {
            let b = super::super::BUILT_IN.iter().find(|b| b.id == card.id).unwrap_or_else(|| panic!("{} has a template", card.id));
            assert_eq!(b.category, super::super::Category::Calendars, "{}", card.id);
            assert!(calendar_body(card.id, &at(2026, 5, 0)).is_some(), "{}", card.id);
        }
    }

    #[test]
    fn a_quarterly_calendar_heads_each_quarter() {
        let body = calendar_body("quarterly-calendar", &at(2027, 4, 0)).expect("a calendar");
        let q: Vec<usize> = ["### Q1: January to March", "### Q2: April to June", "### Q3: July to September", "### Q4: October to December"]
            .iter()
            .map(|h| body.find(h).unwrap_or_else(|| panic!("{h} in {body}")))
            .collect();
        assert!(q.windows(2).all(|w| w[0] < w[1]), "in order");
        assert!(body.starts_with("## 2027"), "{body}");
        let april = body.find("#### April").expect("April under its quarter");
        assert!(q[1] < april && april < q[2], "{body}");
    }

    #[test]
    fn a_fiscal_year_runs_from_july_to_june() {
        // March 2027 is in the fiscal year that began in July 2026.
        let body = calendar_body("fiscal-year", &at(2027, 3, 0)).expect("a calendar");
        assert!(body.starts_with("## Fiscal year 2026-27"), "{body}");
        let july = body.find("#### July 2026").expect("starts in July");
        let june = body.find("#### June 2027").expect("ends in June");
        assert!(july < june, "{body}");
        assert!(body.contains("### Q1: July to September") && body.contains("### Q4: April to June"), "{body}");
        let mut chosen = at(2027, 3, 0);
        chosen.first_month = Some(4);
        let april = calendar_body("fiscal-year", &chosen).expect("from April");
        assert!(april.starts_with("## Fiscal year 2026-27") && april.contains("#### April 2026") && april.contains("#### March 2027"), "{april}");
    }

    #[test]
    fn every_yearly_card_sets_its_boxes_without_losing_a_block() {
        for card in CARDS.into_iter().filter(|c| c.layout == Layout::Side) {
            for format in PageFormat::ALL {
                let (_t, page) = made(format, card.id, Options { layout: None, ..december(Style::Classic, Layout::Side, 0) });
                let boxes = crate::page::containers(&page).expect("boxes");
                assert!(!boxes.is_empty(), "{} {format:?}", card.id);
                assert_eq!(boxes.iter().map(|b| b.blocks).sum::<usize>(), page_blocks(&page).len(), "{} {format:?}", card.id);
                let tables = month_tables(&page).len();
                assert_eq!(tables, if card.yearly { 12 } else { 2 }, "{} {format:?}", card.id);
                for (a, b) in boxes.iter().zip(boxes.iter().skip(1)) {
                    let overlap = a.y == b.y && b.x < a.x + a.width && a.x < b.x + b.width;
                    assert!(!overlap, "{} {format:?}: boxes overlap: {a:?} {b:?}", card.id);
                }
            }
        }
    }

    #[test]
    fn a_grid_of_months_uses_two_letter_days_so_they_fit() {
        let grid = calendar_body("yearly-grid", &at(2027, 1, 0)).expect("a calendar");
        assert_eq!(grid.matches("| Su | Mo | Tu | We | Th | Fr | Sa |").count(), 12, "{grid}");
        let mut stacked = at(2027, 1, 0);
        stacked.layout = Some(Layout::Stacked);
        let list = calendar_body("yearly-grid", &stacked).expect("a calendar");
        assert_eq!(list.matches("| Sun | Mon |").count(), 12, "a column of months has room for three letters");
        let month = calendar_body("monthly-notes", &at(2027, 1, 0)).expect("a calendar");
        assert!(month.contains("| Sun | Mon |"), "{month}");
    }

    #[test]
    fn a_known_month_is_written_exactly() {
        // February 2015 and March 2015 both start on a Sunday; February has exactly four weeks.
        let head = "| Sun | Mon | Tue | Wed | Thu | Fri | Sat |\n| --- | --- | --- | --- | --- | --- | --- |\n";
        let want = format!(
            "## February 2015\n\n{head}| 1 | 2 | 3 | 4 | 5 | 6 | 7 |\n| 8 | 9 | 10 | 11 | 12 | 13 | 14 |\n| 15 | 16 | 17 | 18 | 19 | 20 | 21 |\n| 22 | 23 | 24 | 25 | 26 | 27 | 28 |\n\n\
             ### March 2015\n\n{head}| 1 | 2 | 3 | 4 | 5 | 6 | 7 |\n| 8 | 9 | 10 | 11 | 12 | 13 | 14 |\n| 15 | 16 | 17 | 18 | 19 | 20 | 21 |\n| 22 | 23 | 24 | 25 | 26 | 27 | 28 |\n| 29 | 30 | 31 |  |  |  |  |\n\n\
             ## Notes\n\n*Write your notes here*\n"
        );
        assert_eq!(calendar_body("monthly-calendar", &at(2015, 2, 0)).expect("a calendar"), want);
    }

    #[test]
    fn a_fiscal_year_from_any_month_holds_twelve_months_in_order() {
        for first in 1..=12 {
            for chosen in 1..=12 {
                let mut options = at(2030, chosen, 1);
                options.first_month = Some(first);
                let parts = plan(card("fiscal-year").expect("card"), &options, &Names::default());
                let months: Vec<(i64, u32)> =
                    parts.iter().filter_map(|p| if let Part::Month { year, month, .. } = p { Some((*year, *month)) } else { None }).collect();
                assert_eq!(months.len(), 12, "from {first}, chosen {chosen}");
                assert_eq!(months[0].1, first);
                assert!(months.contains(&(2030, chosen)), "the chosen month is in its own year: from {first}: {months:?}");
                for pair in months.windows(2) {
                    assert_eq!(calendar::next_month(pair[0].0, pair[0].1), pair[1], "from {first}: consecutive");
                }
                assert_eq!(parts.iter().filter(|p| matches!(p, Part::Quarter(_))).count(), 4);
            }
        }
    }

    #[test]
    fn every_card_in_every_week_start_keeps_its_boxes_whole_in_both_formats() {
        for card in CARDS {
            for week_start in 0..7 {
                let mut words = Vec::new();
                for format in PageFormat::ALL {
                    let options = Options { layout: None, ..december(Style::Berry, Layout::Stacked, week_start) };
                    let (_t, page) = made(format, card.id, options);
                    let blocks = page_blocks(&page);
                    let boxes = crate::page::containers(&page).expect("boxes");
                    if card.layout == Layout::Side {
                        assert_eq!(boxes.iter().map(|b| b.blocks).sum::<usize>(), blocks.len(), "{} {format:?} {week_start}", card.id);
                        for (i, a) in boxes.iter().enumerate() {
                            for b in &boxes[i + 1..] {
                                let apart = a.x + a.width <= b.x || b.x + b.width <= a.x || a.y != b.y;
                                assert!(apart, "{} {format:?} {week_start}: {a:?} {b:?}", card.id);
                            }
                        }
                    } else {
                        assert!(boxes.is_empty(), "{}: one column", card.id);
                    }
                    // The words after the date line, the same blocks in both formats.
                    words.push(notecraft_formats::render::blocks_to_markdown(&blocks[1..]));
                }
                assert_eq!(words[0], words[1], "{} week start {week_start}: HTML and Markdown pages hold the same blocks", card.id);
            }
        }
    }

    #[test]
    fn side_by_side_notes_are_words_on_a_ruled_box() {
        for card in CARDS.into_iter().filter(|c| c.layout == Layout::Side) {
            for format in PageFormat::ALL {
                let (_t, page) = made(format, card.id, Options { layout: None, ..december(Style::Meadow, Layout::Side, 0) });
                let boxes = crate::page::containers(&page).expect("boxes");
                let notes = boxes.last().expect("a notes box");
                assert_eq!(notes.paper, Some("college"), "{} {format:?}: ruled behind the words", card.id);
                assert!(boxes[..boxes.len() - 1].iter().all(|b| b.paper.is_none()), "{} {format:?}: only the notes are ruled", card.id);
                assert_eq!(notes.blocks, 2, "{} {format:?}: the heading and the hint", card.id);
                assert!(notes.min_height.is_some_and(|h| h >= 200.0), "{} {format:?}: room to write: {notes:?}", card.id);
                let text = crate::page::load_page(&page).expect("load").body;
                assert!(text.contains("Write your notes here"), "{} {format:?}", card.id);
            }
        }
    }

    #[test]
    fn stacked_notes_have_room_to_write_too() {
        for format in PageFormat::ALL {
            let (_t, page) = made(format, "monthly-calendar", december(Style::Classic, Layout::Stacked, 0));
            assert!(crate::page::containers(&page).expect("boxes").is_empty(), "{format:?}: one column");
            let blocks = page_blocks(&page);
            assert!(matches!(blocks.last(), Some(notecraft_formats::Block::Paragraph(..))), "{format:?}: the notes end in lines to write on");
        }
    }

    fn german() -> Names {
        let words = |list: &[&str]| list.iter().map(|w| (*w).to_string()).collect::<Vec<_>>();
        Names {
            months: words(&["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"])
                .try_into()
                .expect("twelve"),
            weekdays: words(&["So", "Mo", "Di", "Mi", "Do", "Fr", "Sa"]).try_into().expect("seven"),
            short_weekdays: words(&["So", "Mo", "Di", "Mi", "Do", "Fr", "Sa"]).try_into().expect("seven"),
            notes: "Notizen".to_string(),
            notes_hint: "Hier Notizen schreiben".to_string(),
            fiscal_year: "Geschäftsjahr {years}".to_string(),
            quarter: "Q{n}: {from} bis {to}".to_string(),
        }
    }

    #[test]
    fn a_calendar_is_written_in_the_language_it_is_given() {
        let names = german();
        let month = calendar_body_in("monthly-calendar", &at(2027, 2, 1), &names).expect("a calendar");
        assert!(month.contains("## Februar 2027") && month.contains("### März 2027"), "{month}");
        assert!(month.contains("| Mo | Di | Mi | Do | Fr | Sa | So |"), "weeks from Monday, in German: {month}");
        assert!(month.contains("## Notizen") && month.contains("*Hier Notizen schreiben*"), "{month}");
        let fiscal = calendar_body_in("fiscal-year", &at(2027, 3, 0), &names).expect("a calendar");
        assert!(fiscal.starts_with("## Geschäftsjahr 2026-27"), "{fiscal}");
        assert!(fiscal.contains("### Q1: Juli bis September"), "{fiscal}");
        // English is what a calendar is written in when no language is given.
        assert_eq!(calendar_body("monthly-calendar", &at(2027, 2, 1)), calendar_body_in("monthly-calendar", &at(2027, 2, 1), &Names::default()));
    }

    #[test]
    fn a_calendar_comes_in_three_sizes_and_its_boxes_make_room() {
        for size in Size::ALL {
            let scale = size.scale();
            let options = Options { size, ..at(2027, 1, 0) };
            let (widths, _) = calendar_layout("monthly-calendar", &options, 0).expect("a calendar");
            let tables: Vec<f32> = (0..20).filter_map(|b| widths.of(b).map(|w| w[0])).collect();
            assert_eq!(tables, [day_width(LARGE_DAY, size), day_width(SMALL_DAY, size)], "{size:?}: the month and the next one");
            assert!((tables[0] - LARGE_DAY * scale).abs() < 0.01, "{size:?}: the month is scaled");
            let (_, boxes) = calendar_layout("yearly-grid", &options, 0).expect("a calendar");
            let boxes = boxes.expect("boxes");
            let months = &boxes[1..13];
            assert!((months[0].width - (7.0 * day_width(GRID_DAY, size) + 16.0)).abs() < 0.01, "{size:?}: as wide as its table: {:?}", months[0]);
            for row in months.chunks(3) {
                assert!(row[0].x + row[0].width <= row[1].x && row[1].x + row[1].width <= row[2].x, "{size:?}: side by side, apart: {row:?}");
            }
        }
        assert!(Size::Small.scale() < Size::Medium.scale() && Size::Medium.scale() < Size::Large.scale());
        assert_eq!(Size::default(), Size::Medium, "today's size is the usual one");
        assert_eq!(Size::parse(" LARGE "), Some(Size::Large));
    }

    #[test]
    fn a_month_put_into_a_page_is_its_heading_and_one_compact_table() {
        let words = insert_words(Insert::Month, &at(2027, 2, 1), &Names::default());
        let blocks = notecraft_formats::markdown::parse(&words);
        assert_eq!(blocks.len(), 2, "a heading and a table: {words}");
        assert!(words.starts_with("### February 2027\n"), "{words}");
        assert!(words.contains("| Mon | Tue | Wed | Thu | Fri | Sat | Sun |"), "weeks from Monday: {words}");
        assert!(!words.contains("Notes") && !words.contains("March"), "the month alone: {words}");
        for size in Size::ALL {
            let mut widths = Widths::default();
            insert_layout(Insert::Month, &Options { size, ..at(2027, 2, 1) }, 5, &mut widths);
            let day = day_width(SMALL_DAY, size);
            assert_eq!(widths.of(6), Some(&[day; 7][..]), "{size:?}: the table after its heading, at the place given");
            assert_eq!(widths.of(5), None, "{size:?}: the heading has no columns");
        }
    }

    #[test]
    fn a_year_put_into_a_page_is_its_title_and_twelve_small_months_from_the_month_it_starts_in() {
        let year = Options { first_month: Some(7), ..at(2027, 1, 0) };
        let words = insert_words(Insert::Year, &year, &Names::default());
        let blocks = notecraft_formats::markdown::parse(&words);
        assert_eq!(blocks.len(), 1 + 12 * 2, "a title and twelve months: {words}");
        assert!(words.starts_with("## Fiscal year 2027-28\n"), "the year chosen is the one it starts in: {words}");
        assert!(words.contains("### July 2027") && words.contains("### June 2028"), "{words}");
        assert!(!words.contains("Notes"), "{words}");
        let calendar = insert_words(Insert::Year, &Options { first_month: None, ..at(2027, 9, 0) }, &Names::default());
        assert!(calendar.starts_with("## 2027\n") && calendar.contains("### January") && calendar.contains("### December"), "{calendar}");
        let mut widths = Widths::default();
        insert_layout(Insert::Year, &year, 3, &mut widths);
        let tables: Vec<usize> = (0..40).filter(|b| widths.of(*b).is_some()).collect();
        assert_eq!(tables, (0..12).map(|m| 3 + 2 + 2 * m).collect::<Vec<_>>(), "each month's table after its heading, after the title");
        assert_eq!(widths.of(5), Some(&[SMALL_DAY; 7][..]));
    }

    #[test]
    fn a_calendar_goes_into_a_page_after_the_block_given_and_moves_what_follows_down() {
        for format in PageFormat::ALL {
            let (_t, page) = made(format, "monthly-calendar", at(2027, 1, 0));
            let before = page_blocks(&page);
            let tables = month_tables(&page);
            let first = insert_into(&page, Some(0), Insert::Month, &at(2027, 5, 1), &Names::default()).expect("inserted");
            assert_eq!(first, 1, "{format:?}: right after the block given");
            let after = page_blocks(&page);
            assert_eq!(after.len(), before.len() + 2, "{format:?}");
            assert!(matches!(after[2], notecraft_formats::Block::Table { .. }), "{format:?}: {:?}", after[1]);
            let widths = crate::page::table_columns(&page).expect("widths");
            assert_eq!(widths.of(2), Some(&[SMALL_DAY; 7][..]), "{format:?}: the new month, compact");
            for t in tables {
                assert_eq!(widths.of(t + 2).map(|w| w.len()), Some(7), "{format:?}: the old months' widths moved down with them");
            }
            // At the end when no block is given.
            let end = insert_into(&page, None, Insert::Year, &at(2027, 5, 1), &Names::default()).expect("inserted");
            assert_eq!(end, after.len(), "{format:?}");
            assert_eq!(page_blocks(&page).len(), after.len() + 25, "{format:?}");
        }
        // A page in boxes: the box the block is in holds the new blocks too.
        for format in PageFormat::ALL {
            let (_t, page) = made(format, "monthly-notes", at(2027, 1, 0));
            let boxes = crate::page::containers(&page).expect("boxes");
            insert_into(&page, Some(0), Insert::Month, &at(2027, 5, 1), &Names::default()).expect("inserted");
            let now = crate::page::containers(&page).expect("boxes");
            assert_eq!(now[0].blocks, boxes[0].blocks + 2, "{format:?}");
            assert_eq!(now[1].blocks, boxes[1].blocks, "{format:?}");
        }
    }

    #[test]
    fn a_calendar_goes_into_a_page_whose_boxes_are_on_its_older_head_line() {
        for format in PageFormat::ALL {
            let (_t, page) = made(format, "monthly-calendar", at(2027, 1, 0));
            let two = if format == PageFormat::Html { "<p>one</p>\n<p>two</p>\n" } else { "one\n\ntwo\n" };
            crate::page::save_body(&page, two).expect("two lines");
            assert_eq!(page_blocks(&page).len(), 2, "{format:?}");
            let file = page_file(&page).expect("page").1;
            let text = std::fs::read_to_string(&file).expect("read");
            let older = match format {
                PageFormat::Html => notecraft_formats::html::set_meta(&text, "notecraft:containers", "0,0,300,1;400,0,300,1"),
                PageFormat::Cmgfm => text.replacen("---\n", "---\ncontainers: 0,0,300,1;400,0,300,1\n", 1),
            };
            std::fs::write(&file, &older).expect("write");
            assert_eq!(crate::page::containers(&page).expect("boxes").len(), 2, "{format:?}: the older line is read: {older}");
            insert_into(&page, Some(0), Insert::Month, &at(2027, 5, 1), &Names::default()).expect("inserted");
            let boxes = crate::page::containers(&page).expect("boxes");
            assert_eq!(boxes.iter().map(|b| b.blocks).collect::<Vec<_>>(), [3, 1], "{format:?}: the first box holds the month too");
        }
    }

    #[test]
    fn a_block_past_the_end_puts_the_calendar_at_the_end() {
        let (_t, page) = made(PageFormat::Cmgfm, "monthly-calendar", at(2027, 1, 0));
        let count = page_blocks(&page).len();
        assert_eq!(insert_into(&page, Some(usize::MAX), Insert::Month, &at(2027, 5, 1), &Names::default()).expect("inserted"), count);
    }

    #[test]
    fn a_calendar_put_into_a_page_takes_its_colours() {
        let mut widths = Widths::default();
        insert_layout(Insert::Month, &Options { style: Style::Berry, today: Some((2027, 2, 10)), ..at(2027, 2, 1) }, 0, &mut widths);
        let line = notecraft_model::tablecols::write(&widths);
        assert!(!line.is_empty(), "coloured: {line}");
        let mut plain = Widths::default();
        insert_layout(Insert::Month, &Options { style: Style::Plain, ..at(2027, 2, 1) }, 0, &mut plain);
        assert_ne!(notecraft_model::tablecols::write(&plain), line, "plain leaves the colours out");
    }

    #[test]
    fn a_month_with_notes_beside_it_draws_both_months_small() {
        for size in Size::ALL {
            let options = Options { size, ..at(2027, 1, 0) };
            let (widths, boxes) = calendar_layout("monthly-notes", &options, 0).expect("a calendar");
            let tables: Vec<f32> = (0..20).filter_map(|b| widths.of(b).map(|w| w[0])).collect();
            let small = day_width(SMALL_DAY, size);
            assert_eq!(tables, [small, small], "{size:?}: both months are compact beside the notes");
            let boxes = boxes.expect("boxes");
            assert!((boxes[0].width - (7.0 * small + 16.0)).abs() < 0.01, "{size:?}: the months' box is as wide as a table: {:?}", boxes[0]);
            assert!(boxes[0].x + boxes[0].width < boxes[1].x, "{size:?}: the notes sit beside: {boxes:?}");
        }
    }

    #[test]
    fn styles_and_layouts_read_back_from_their_names() {
        for style in Style::ALL {
            assert_eq!(Style::parse(style.id()), Some(style));
        }
        for layout in Layout::ALL {
            assert_eq!(Layout::parse(layout.id()), Some(layout));
        }
        assert_eq!(Style::parse("Neon"), None);
        assert_eq!(Layout::parse(" SIDE "), Some(Layout::Side));
    }

    #[test]
    fn a_calendar_month_is_drawn_large_and_the_next_one_small() {
        for format in PageFormat::ALL {
            let t = TempDir::new("templates-calendar-widths");
            let (root, sec, settings) = section(&t, format);
            let monthly = new_page(&find(&root, "builtin:monthly-calendar").expect("monthly"), &sec, &settings).expect("page");
            let widths = crate::page::table_columns(&monthly).expect("widths");
            let tables = month_tables(&monthly);
            assert_eq!(tables.len(), 2, "{format:?}");
            assert_eq!(widths.of(tables[0]), Some(&[LARGE_DAY; 7][..]), "{format:?}: the month is large");
            assert_eq!(widths.of(tables[1]), Some(&[SMALL_DAY; 7][..]), "{format:?}: the next month is small");

            let yearly = new_page(&find(&root, "builtin:yearly-calendar").expect("yearly"), &sec, &settings).expect("page");
            let widths = crate::page::table_columns(&yearly).expect("widths");
            let tables = month_tables(&yearly);
            assert_eq!(tables.len(), 12, "{format:?}");
            for block in tables {
                assert_eq!(widths.of(block), Some(&[SMALL_DAY; 7][..]), "{format:?}: block {block}");
            }
        }
    }
}
