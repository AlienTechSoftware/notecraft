//! Calendar pages: the words of a monthly or yearly calendar, made for the month a page is
//! created in, and the widths its tables are drawn at. The dates come from
//! `notecraft_model::calendar`.

use crate::error::Result;
use crate::tree::page_file;
use notecraft_model::tablecols::{Align, Widths};
use notecraft_model::{Container, NodeColor, calendar};
use std::path::Path;

/// What a calendar card draws in the gallery: a month of days and room for notes.
pub(super) const CALENDAR_CARD: &str = "| Sun | Mon | Tue | Wed | Thu | Fri | Sat |\n| --- | --- | --- | --- | --- | --- | --- |\n|  |  | 1 | 2 | 3 | 4 | 5 |\n| 6 | 7 | 8 | 9 | 10 | 11 | 12 |\n| 13 | 14 | 15 | 16 | 17 | 18 | 19 |\n| 20 | 21 | 22 | 23 | 24 | 25 | 26 |\n| 27 | 28 | 29 | 30 | 31 |  |  |\n\n## Notes\n";

/// The words of a new calendar page: for `monthly-calendar`, `month` of `year` and the month after
/// it; for `yearly-calendar`, every month of `year`. Weeks start on `week_start` (0 is Sunday).
/// `None` for a template that is not a calendar.
pub fn calendar_body(id: &str, year: i64, month: u32, week_start: u32) -> Option<String> {
    let mut out = String::new();
    match id {
        "monthly-calendar" => {
            let (next_year, next) = calendar::next_month(year, month);
            out.push_str(&format!("## {} {year}\n\n{}\n", MONTHS[month_index(month)], month_table(year, month, week_start)));
            out.push_str(&format!("### {} {next_year}\n\n{}\n", MONTHS[month_index(next)], month_table(next_year, next, week_start)));
        }
        "yearly-calendar" => {
            out.push_str(&format!("## {year}\n\n"));
            for m in 1..=12 {
                out.push_str(&format!("### {}\n\n{}\n", MONTHS[month_index(m)], month_table(year, m, week_start)));
            }
        }
        _ => return None,
    }
    out.push_str("## Notes\n");
    Some(out)
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

fn month_index(month: u32) -> usize {
    (month.clamp(1, 12) - 1) as usize
}

/// One month as a Markdown table: the weekdays, then a row a week, blank outside the month.
fn month_table(year: i64, month: u32, week_start: u32) -> String {
    let row = |cells: Vec<String>| format!("| {} |\n", cells.join(" | "));
    let order = calendar::weekday_order(week_start);
    let mut out = row(order.iter().map(|d| WEEKDAYS[*d as usize].to_string()).collect());
    out.push_str(&row(vec!["---".to_string(); 7]));
    for week in calendar::month_weeks(year, month, week_start) {
        out.push_str(&row(week.iter().map(|d| d.map(|d| d.to_string()).unwrap_or_default()).collect()));
    }
    out
}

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
fn table_blocks(page: &Path) -> Vec<usize> {
    page_blocks(page).iter().enumerate().filter(|(_, b)| matches!(b, notecraft_formats::Block::Table { .. })).map(|(i, _)| i).collect()
}

/// The month the `n`th table of a calendar page shows.
fn shown_month(id: &str, options: &Options, n: usize) -> (i64, u32) {
    if id == "monthly-calendar" {
        if n == 0 { (options.year, options.month) } else { calendar::next_month(options.year, options.month) }
    } else {
        (options.year, n as u32 + 1)
    }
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

/// What a calendar page is made for: its month, the day weeks start on, its colours and layout,
/// and the day to mark as today, if it is in one of the months shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub year: i64,
    pub month: u32,
    /// 0 is Sunday, 6 is Saturday.
    pub week_start: u32,
    pub style: Style,
    pub layout: Layout,
    pub today: Option<(i64, u32, u32)>,
}

impl Options {
    /// This month, weeks from Sunday, the default colours and layout, today marked.
    pub fn now() -> Options {
        let (year, month, day) = calendar::today();
        Options { year, month, week_start: 0, style: Style::default(), layout: Layout::default(), today: Some((year, month, day)) }
    }
}

/// Lays out a new calendar page: its column widths, colours and boxes.
pub(super) fn arrange(page: &Path, id: &str, options: &Options) -> Result<()> {
    let tables = table_blocks(page);
    let order = calendar::weekday_order(options.week_start);
    let mut widths = Widths::default();
    for (n, &block) in tables.iter().enumerate() {
        let (year, month) = shown_month(id, options, n);
        let day = match (id, options.layout) {
            ("monthly-calendar", _) if n == 0 => LARGE_DAY,
            ("yearly-calendar", Layout::Side) => GRID_DAY,
            _ => SMALL_DAY,
        };
        widths.set(block, 0, day, &[day; 7]);
        let weeks = calendar::month_weeks(year, month, options.week_start);
        let every: Vec<(usize, usize)> = (0..=weeks.len()).flat_map(|r| (0..7).map(move |c| (r, c))).collect();
        widths.set_align(block, &every, Some(Align::Center));
        let Some((head, weekend, today)) = options.style.colours() else { continue };
        widths.set_shade(block, &(0..7).map(|c| (0, c)).collect::<Vec<_>>(), Some(head));
        let ends: Vec<(usize, usize)> = (1..=weeks.len()).flat_map(|r| (0..7).filter(|&c| matches!(order[c], 0 | 6)).map(move |c| (r, c))).collect();
        widths.set_shade(block, &ends, Some(weekend));
        if let Some((y, m, d)) = options.today.filter(|&(y, m, _)| (y, m) == (year, month)) {
            let _ = (y, m);
            for (r, week) in weeks.iter().enumerate() {
                if let Some(c) = week.iter().position(|&cell| cell == Some(d)) {
                    widths.set_shade(block, &[(r + 1, c)], Some(today));
                }
            }
        }
    }
    crate::page::set_table_columns(page, &widths)?;
    if options.layout == Layout::Side && !tables.is_empty() {
        let total = page_blocks(page).len();
        crate::page::set_containers(page, &side_boxes(id, &tables, total))?;
    }
    Ok(())
}

/// How far apart boxes are set, and how much room a title and a row of months take.
const GAP: f32 = 24.0;
const TITLE_HEIGHT: f32 = 90.0;
const MONTH_HEIGHT: f32 = 240.0;

/// The boxes of a side-by-side calendar page. `tables` are where its tables are among its
/// `total` blocks; each month is a heading and the table under it.
fn side_boxes(id: &str, tables: &[usize], total: usize) -> Vec<Container> {
    let table_width = |day: f32| 7.0 * day + 16.0;
    let last = tables[tables.len() - 1];
    if id == "monthly-calendar" {
        let width = table_width(LARGE_DAY);
        return vec![Container::new(0.0, 0.0, width, last + 1), Container::new(width + GAP, 0.0, 320.0, total - last - 1)];
    }
    let month = table_width(GRID_DAY);
    let first = tables[0] - 1;
    let mut boxes = vec![Container::new(0.0, 0.0, 3.0 * month + 2.0 * GAP, first)];
    for (n, _) in tables.iter().enumerate() {
        let (row, col) = (n / 3, n % 3);
        boxes.push(Container::new(col as f32 * (month + GAP), TITLE_HEIGHT + row as f32 * MONTH_HEIGHT, month, 2));
    }
    let rows = tables.len().div_ceil(3) as f32;
    boxes.push(Container::new(0.0, TITLE_HEIGHT + rows * MONTH_HEIGHT, 3.0 * month + 2.0 * GAP, total - last - 1));
    boxes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page_templates::{find, new_page, new_page_with, tests::section};
    use crate::testing::TempDir;
    use notecraft_formats::markdown;
    use notecraft_model::PageFormat;

    #[test]
    fn a_monthly_calendar_shows_the_month_and_the_next_one() {
        let body = calendar_body("monthly-calendar", 2026, 12, 0).expect("a calendar");
        let december = body.find("## December 2026").expect("the month");
        let january = body.find("January 2027").expect("the next month, across the new year");
        let notes = body.find("## Notes").expect("room to write");
        assert!(december < january && january < notes, "{body}");
        assert!(body.contains("| Sun | Mon | Tue | Wed | Thu | Fri | Sat |"), "{body}");
        // 1 December 2026 is a Tuesday.
        assert!(body.contains("|  |  | 1 | 2 | 3 | 4 | 5 |"), "{body}");
        assert!(body.contains("| 27 | 28 | 29 | 30 | 31 |  |  |"), "{body}");
        let monday = calendar_body("monthly-calendar", 2026, 12, 1).expect("a calendar");
        assert!(monday.contains("| Mon | Tue | Wed | Thu | Fri | Sat | Sun |"), "{monday}");
        assert!(monday.contains("|  | 1 | 2 | 3 | 4 | 5 | 6 |"), "{monday}");
    }

    #[test]
    fn a_yearly_calendar_has_each_month_once() {
        let body = calendar_body("yearly-calendar", 2024, 7, 0).expect("a calendar");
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
        assert_eq!(calendar_body("weekly-planner", 2026, 1, 0), None);
        assert_eq!(calendar_body("to-do-list", 2026, 1, 0), None);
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
        Options { year: 2026, month: 12, week_start, style, layout, today: Some((2026, 12, 29)) }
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
            assert_eq!(table_blocks(&page).len(), 2, "{format:?}: both months are still tables");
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
            assert_eq!(table_blocks(&page).len(), 12, "{format:?}");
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
            let tables = table_blocks(&monthly);
            assert_eq!(tables.len(), 2, "{format:?}");
            assert_eq!(widths.of(tables[0]), Some(&[LARGE_DAY; 7][..]), "{format:?}: the month is large");
            assert_eq!(widths.of(tables[1]), Some(&[SMALL_DAY; 7][..]), "{format:?}: the next month is small");

            let yearly = new_page(&find(&root, "builtin:yearly-calendar").expect("yearly"), &sec, &settings).expect("page");
            let widths = crate::page::table_columns(&yearly).expect("widths");
            let tables = table_blocks(&yearly);
            assert_eq!(tables.len(), 12, "{format:?}");
            for block in tables {
                assert_eq!(widths.of(block), Some(&[SMALL_DAY; 7][..]), "{format:?}: block {block}");
            }
        }
    }
}
