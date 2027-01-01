//! Thumbnails for the Templates pane: a small page drawn from a template's own words and paper,
//! in NoteCraft's colours, so the pane shows what a new page will look like without any image
//! files. The layout comes from the template's Markdown body, so a thumbnail always matches the
//! page the template makes.

use egui::{Color32, Pos2, Rect, Stroke, pos2, vec2};

use crate::ribbon::{RuleLines, paper_dots};

/// One thing on the thumbnail, from one line of the template's words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mark {
    /// A `#` or `##` heading: a short, dark bar.
    Heading,
    /// A plain line of words: a long, light bar.
    Line,
    /// A bullet point, as a dot and a bar.
    Bullet,
    /// A numbered item, as a small number and a bar.
    Number,
    /// A to-do item: a box, filled when checked.
    Check { checked: bool },
    /// A table, as its rows (the header one of them) and its columns, drawn as a small grid.
    Table { rows: usize, columns: usize },
    /// A blank line: a gap.
    Gap,
}

/// The marks for a template's Markdown body, in order. A table's rows are one mark.
pub fn marks(body: &str) -> Vec<Mark> {
    let mut out: Vec<Mark> = Vec::new();
    for raw in body.lines() {
        let line = raw.trim();
        if line.starts_with('|') {
            // The line under the header (`| --- |`) only says where the header ends.
            let rule = line.contains('-') && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '));
            match out.last_mut() {
                Some(Mark::Table { rows, .. }) if !rule => *rows += 1,
                Some(Mark::Table { .. }) => {}
                _ => out.push(Mark::Table { rows: 1, columns: line.trim_matches('|').split('|').count() }),
            }
            continue;
        }
        let mark = if line.is_empty() {
            Mark::Gap
        } else if line.starts_with("# ") || line.starts_with("## ") || line == "#" || line == "##" {
            Mark::Heading
        } else if line.starts_with("- [ ]") {
            Mark::Check { checked: false }
        } else if line.starts_with("- [x]") || line.starts_with("- [X]") {
            Mark::Check { checked: true }
        } else if line.starts_with("- ") || line == "-" {
            Mark::Bullet
        } else if line.split_once(". ").is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())) {
            Mark::Number
        } else {
            Mark::Line
        };
        out.push(mark);
    }
    out
}

/// The paper a thumbnail is drawn on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paper {
    Plain,
    Ruled,
    Grid,
    Dots(RuleLines),
}

/// The paper for a template's paper name, as `page.paper` writes it.
pub fn paper_for(name: Option<&str>) -> Paper {
    match name {
        Some("grid-medium") | Some("grid") => Paper::Grid,
        Some("dots-small") => Paper::Dots(RuleLines::DotsSmall),
        Some("dots-medium") => Paper::Dots(RuleLines::DotsMedium),
        Some("dots-large") => Paper::Dots(RuleLines::DotsLarge),
        Some("dots-triangle") => Paper::Dots(RuleLines::DotsTriangle),
        // A page given no lines says `none` in its file (#1106).
        Some("none") | None => Paper::Plain,
        Some(_) => Paper::Ruled,
    }
}

/// The colours a thumbnail is drawn in. They come from the theme, so every theme gets a readable
/// thumbnail.
#[derive(Clone, Copy, Debug)]
pub struct Colours {
    pub page: Color32,
    pub rule: Color32,
    pub words: Color32,
    pub heading: Color32,
    pub edge: Color32,
}

/// Paints the template's page into `rect`: the paper, then its marks from the top down, stopping
/// A card name too wide for its card, as two lines: broken at the space nearest its middle, or
/// whole when it is one word.
pub fn split_name(name: &str) -> (&str, Option<&str>) {
    let middle = name.chars().count() / 2;
    let space = name.char_indices().enumerate().filter(|(_, (_, c))| *c == ' ').min_by_key(|(n, _)| n.abs_diff(middle)).map(|(_, (at, _))| at);
    match space {
        Some(at) => (&name[..at], Some(&name[at + 1..])),
        None => (name, None),
    }
}

/// The icon a built-in template's card shows in its corner, as `(name, svg)`, if it has one.
pub fn badge(id: &str) -> Option<(&'static str, &'static [u8])> {
    id.strip_prefix("builtin:")
        .and_then(notecraft_store::page_templates::calendar_card)
        .map(|_| -> (&'static str, &'static [u8]) { ("calendar", include_bytes!("../assets/fluent-color/calendar.svg")) })
}

/// where the page ends. A right-to-left layout draws the marks from the right edge.
pub fn paint(ui: &mut egui::Ui, rect: Rect, body: &str, paper: Paper, colours: Colours, rtl: bool, picture: Option<&str>) {
    let painter = ui.painter().clone();
    painter.rect_filled(rect, 2.0, colours.page);
    // The picture a template gives its page, drawn at thumbnail scale over the colour.
    if let Some(name) = picture {
        crate::page_background::paint_scaled(ui, rect, name, rtl, rect.width() / 240.0);
    }
    let painter = ui.painter().clone();
    painter.rect_stroke(rect, 2.0, Stroke::new(1.0, colours.edge), egui::StrokeKind::Inside);
    let step = 6.0;
    let inner = rect.shrink(4.0);
    match paper {
        Paper::Plain => {}
        Paper::Ruled => {
            let mut y = inner.top() + 12.0;
            while y < inner.bottom() {
                painter.line_segment([pos2(inner.left(), y), pos2(inner.right(), y)], Stroke::new(0.5, colours.rule));
                y += step;
            }
        }
        Paper::Dots(rules) => {
            for at in paper_dots(inner.shrink(1.0), rules, 0.5, inner.min) {
                painter.circle_filled(at, 0.6, colours.rule);
            }
        }
        Paper::Grid => {
            let mut y = inner.top();
            while y < inner.bottom() {
                painter.line_segment([pos2(inner.left(), y), pos2(inner.right(), y)], Stroke::new(0.5, colours.rule));
                y += step;
            }
            let mut x = inner.left();
            while x < inner.right() {
                painter.line_segment([pos2(x, inner.top()), pos2(x, inner.bottom())], Stroke::new(0.5, colours.rule));
                x += step;
            }
        }
    }
    let mut y = inner.top() + 2.0;
    let x_at = |offset: f32| -> f32 { if rtl { inner.right() - offset } else { inner.left() + offset } };
    // The bar for one line of words, starting `from` in from the margin and `len` long, at height `at`.
    let span = |at: f32, from: f32, len: f32| -> [Pos2; 2] {
        let a = x_at(from);
        let b = if rtl { a - len } else { a + len };
        [pos2(a, at + 2.0), pos2(b, at + 2.0)]
    };
    for mark in marks(body) {
        if y > inner.bottom() - 3.0 {
            break;
        }
        match mark {
            Mark::Gap => y += 3.0,
            Mark::Heading => {
                painter.line_segment(span(y, 0.0, inner.width() * 0.7), Stroke::new(2.4, colours.heading));
                y += 6.0;
            }
            Mark::Line => {
                painter.line_segment(span(y, 0.0, inner.width()), Stroke::new(1.2, colours.words));
                y += 4.0;
            }
            Mark::Bullet => {
                painter.circle_filled(pos2(x_at(1.5), y + 2.0), 1.2, colours.words);
                painter.line_segment(span(y, 5.0, inner.width() - 5.0), Stroke::new(1.2, colours.words));
                y += 4.5;
            }
            Mark::Number => {
                painter.line_segment(span(y, 6.0, inner.width() - 6.0), Stroke::new(1.2, colours.words));
                y += 4.5;
            }
            Mark::Check { checked } => {
                let b = if rtl {
                    // The box sits at the margin edge, so the text bar that starts 5 points in does not run into it.
                    Rect::from_min_size(pos2(x_at(0.0) - 3.0, y), vec2(3.0, 3.0))
                } else {
                    Rect::from_min_size(pos2(x_at(0.0), y), vec2(3.0, 3.0))
                };
                painter.rect_stroke(b, 0.5, Stroke::new(0.8, colours.words), egui::StrokeKind::Inside);
                if checked {
                    painter.rect_filled(b.shrink(0.8), 0.0, colours.heading);
                }
                painter.line_segment(span(y, 5.0, inner.width() - 5.0), Stroke::new(1.2, colours.words));
                y += 4.5;
            }
            Mark::Table { rows, columns } => {
                // A small grid: the header row tinted like a heading, a line under each row and
                // between columns, as many as fit.
                let row_h = 4.0;
                let h = (rows as f32 * row_h).min(inner.bottom() - y);
                let table = Rect::from_min_max(pos2(inner.left(), y), pos2(inner.right(), y + h));
                let thin = Stroke::new(0.5, colours.words);
                painter.rect_filled(
                    Rect::from_min_max(table.min, pos2(table.right(), (y + row_h).min(table.bottom()))),
                    0.0,
                    colours.heading.gamma_multiply(0.35),
                );
                for r in 1..rows {
                    let at = y + r as f32 * row_h;
                    if at < table.bottom() {
                        painter.line_segment([pos2(table.left(), at), pos2(table.right(), at)], thin);
                    }
                }
                let columns = columns.clamp(1, 8);
                for c in 1..columns {
                    let at = table.left() + table.width() * c as f32 / columns as f32;
                    painter.line_segment([pos2(at, table.top()), pos2(at, table.bottom())], thin);
                }
                painter.rect_stroke(table, 0.0, Stroke::new(0.6, colours.words), egui::StrokeKind::Inside);
                y += h + 2.0;
            }
        }
    }
}

/// The words of a saved page as the marks above read them. A Markdown page is already that. An
/// HTML page has its tags turned into the same lines: headings and list items keep their shape,
/// and every other tag goes.
pub fn plain_words(text: &str, html: bool) -> String {
    if !html {
        return text.to_string();
    }
    let mut out = String::new();
    let mut tag = String::new();
    let mut in_tag = false;
    for ch in text.chars() {
        if in_tag {
            if ch == '>' {
                in_tag = false;
                let closing = tag.starts_with('/');
                let name = tag.trim_start_matches('/').split_whitespace().next().unwrap_or("").to_ascii_lowercase();
                match (name.as_str(), closing) {
                    ("h1" | "h2" | "h3" | "h4" | "h5" | "h6", false) => out.push_str("\n## "),
                    ("li", false) => out.push_str("\n- "),
                    ("p" | "div" | "li" | "tr" | "br" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6", _) => out.push('\n'),
                    _ => {}
                }
                tag.clear();
            } else {
                tag.push(ch);
            }
        } else if ch == '<' {
            in_tag = true;
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_store::page_templates::BUILT_IN;

    #[test]
    fn headings_bullets_and_checks_are_read_from_the_words() {
        let got = marks("## Key ideas\n\n- one\n- [ ] two\n- [x] three\n1. four\nplain words\n");
        assert_eq!(
            got,
            vec![Mark::Heading, Mark::Gap, Mark::Bullet, Mark::Check { checked: false }, Mark::Check { checked: true }, Mark::Number, Mark::Line,]
        );
    }

    #[test]
    fn a_table_is_one_mark_with_its_rows_and_columns_counted() {
        let got = marks("| Term | Meaning |\n| --- | --- |\n|  |  |\n");
        assert_eq!(got, vec![Mark::Table { rows: 2, columns: 2 }], "the line under the header is not a row");
        let month = marks(
            "| S | M | T | W | T | F | S |\n| --- | --- | --- | --- | --- | --- | --- |\n| 1 | 2 | 3 | 4 | 5 | 6 | 7 |\n| 8 | 9 | 10 | 11 | 12 | 13 | 14 |\n",
        );
        assert_eq!(month, vec![Mark::Table { rows: 3, columns: 7 }]);
    }

    #[test]
    fn every_built_in_template_has_a_thumbnail_to_draw() {
        for template in BUILT_IN {
            let got = marks(template.body);
            if template.body.is_empty() {
                assert!(got.is_empty(), "{} is only paper", template.id);
            } else {
                assert!(!got.is_empty(), "{} has words, so it has marks", template.id);
            }
        }
    }

    #[test]
    fn the_calendars_carry_the_calendar_icon_and_the_others_none() {
        for template in BUILT_IN {
            let id = format!("builtin:{}", template.id);
            let got = badge(&id).map(|(name, _)| name);
            let want = notecraft_store::page_templates::calendar_card(template.id).map(|_| "calendar");
            assert_eq!(got, want, "{id}");
        }
        assert_eq!(badge("saved:monthly-calendar"), None, "a saved template draws its own page");
    }

    #[test]
    fn a_long_card_name_breaks_at_the_space_nearest_its_middle() {
        assert_eq!(split_name("Monthly with Notes"), ("Monthly", Some("with Notes")));
        assert_eq!(split_name("Monthly Calendar"), ("Monthly", Some("Calendar")));
        assert_eq!(split_name("Arabesque Edge (RTL)"), ("Arabesque", Some("Edge (RTL)")));
        assert_eq!(split_name("Quarters"), ("Quarters", None), "one word stays whole");
        assert_eq!(split_name("شهري مع ملاحظات"), ("شهري مع", Some("ملاحظات")), "split on a character boundary");
        assert_eq!(split_name("月間とメモ"), ("月間とメモ", None), "no space, no break");
        assert_eq!(split_name(""), ("", None));
    }

    #[test]
    fn html_words_keep_their_shape_and_lose_their_tags() {
        let words = plain_words("<h2>Title</h2><p>Some <b>bold</b> text</p><ul><li>one</li></ul>", true);
        assert!(words.contains("## Title"), "{words:?}");
        assert!(words.contains("Some bold text"), "{words:?}");
        assert!(words.contains("- one"), "{words:?}");
        assert!(!words.contains('<'), "no tags are left: {words:?}");
        assert_eq!(plain_words("## kept", false), "## kept");
    }

    #[test]
    fn paper_names_preserve_the_saved_paper() {
        assert_eq!(paper_for(None), Paper::Plain);
        assert_eq!(paper_for(Some("none")), Paper::Plain, "a page given no lines (#1106)");
        assert_eq!(paper_for(Some("college")), Paper::Ruled);
        for rules in RuleLines::DOTS {
            assert_eq!(paper_for(Some(rules.id())), Paper::Dots(rules));
        }
        assert_eq!(paper_for(Some("grid-medium")), Paper::Grid);
    }
}
