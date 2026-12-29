//! Calendar pages: the words of a monthly or yearly calendar, made for the month a page is
//! created in, and the widths its tables are drawn at. The dates come from
//! `notecraft_model::calendar`.

use crate::error::Result;
use crate::tree::page_file;
use notecraft_formats::{html, markdown};
use notecraft_model::{PageFormat, calendar};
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

/// Where the page's tables are among its blocks, as its table layout counts them.
fn table_blocks(page: &Path) -> Vec<usize> {
    let Ok(loaded) = crate::page::load_page(page) else { return Vec::new() };
    let words = match page_file(page).map(|(f, _)| f) {
        Some(PageFormat::Html) => html::to_markdown(&loaded.body),
        _ => loaded.body,
    };
    markdown::parse(&words).iter().enumerate().filter(|(_, b)| matches!(b, notecraft_formats::Block::Table { .. })).map(|(i, _)| i).collect()
}

/// Draws a new calendar page's month large and the other months small.
pub(super) fn size_calendar(page: &Path, id: &str) -> Result<()> {
    let mut widths = notecraft_model::tablecols::Widths::default();
    for (n, block) in table_blocks(page).into_iter().enumerate() {
        let day = if id == "monthly-calendar" && n == 0 { LARGE_DAY } else { SMALL_DAY };
        widths.set(block, 0, day, &[day; 7]);
    }
    crate::page::set_table_columns(page, &widths)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page_templates::{find, new_page, tests::section};
    use crate::testing::TempDir;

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
