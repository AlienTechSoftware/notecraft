//! Home > Follow-up Task (issue #551): a task made from what is selected on the page, with the
//! day it is due and a link back to the page, as OneNote's Outlook Tasks makes one.
//!
//! NoteCraft signs in to no task service. The task is shown for review first, then written as
//! a calendar task file (`.ics`, a `VTODO`, by the `task.create` command) and handed to the
//! task list the system opens such files with, or saved where the person chooses. The page is
//! not changed: its To Do tags work as they always have, with no account.

use crate::app::{modal_backdrop, modal_button, modal_button_enabled, stay_above};
use crate::theme::Tokens;
use egui::{Align2, vec2};
use notecraft_formats::ics::{format_date, parse_date};
use std::path::PathBuf;

/// When a task is due, as the ribbon's menu offers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    Today,
    Tomorrow,
    /// The Friday of this week, or today at the weekend.
    ThisWeek,
    /// The Friday of next week.
    NextWeek,
    NoDate,
    /// A day the person writes in the dialog. It starts on today.
    Custom,
}

impl Due {
    pub const ALL: [Due; 6] = [Due::Today, Due::Tomorrow, Due::ThisWeek, Due::NextWeek, Due::NoDate, Due::Custom];

    pub fn label(self) -> &'static str {
        match self {
            Due::Today => crate::tl_id!("ui.task_due_today"),
            Due::Tomorrow => crate::tl_id!("ui.task_due_tomorrow"),
            Due::ThisWeek => crate::tl_id!("ui.task_due_this_week"),
            Due::NextWeek => crate::tl_id!("ui.task_due_next_week"),
            Due::NoDate => crate::tl_id!("ui.task_due_no_date"),
            Due::Custom => crate::tl_id!("ui.task_due_custom"),
        }
    }

    /// The day it stands for, as days since 1970, counted from `today`.
    pub fn day(self, today: i64) -> Option<i64> {
        // 1 January 1970 was a Thursday: Monday is 0.
        let weekday = (today + 3).rem_euclid(7);
        match self {
            Due::Today | Due::Custom => Some(today),
            Due::Tomorrow => Some(today + 1),
            Due::ThisWeek if weekday <= 4 => Some(today + 4 - weekday),
            Due::ThisWeek => Some(today),
            Due::NextWeek => Some(today + 7 - weekday + 4),
            Due::NoDate => None,
        }
    }
}

/// Today on the person's clock, as days since 1970.
pub fn today() -> i64 {
    (notecraft_model::time::now_secs() + i64::from(notecraft_model::time::local_offset())).div_euclid(86_400)
}

/// The task as it is being reviewed, kept by the window between frames.
#[derive(Clone, Debug, Default)]
pub struct Choice {
    /// The page the task comes from.
    pub page: PathBuf,
    pub title: String,
    pub notes: String,
    /// The day it is due as `YYYY-MM-DD`, or empty for no date.
    pub due: String,
    /// Put the link back to the page in the task.
    pub link: bool,
    /// That link, shown so the person can see what goes out.
    pub uri: String,
    /// Why the last try did not work.
    pub error: Option<String>,
}

impl Choice {
    /// A task from `text` (the words selected, or the line the caret is in), due `due`.
    pub fn new(page: PathBuf, text: &str, fallback_title: &str, due: Due, uri: Option<String>) -> Choice {
        let (title, notes) = title_and_notes(text);
        let title = if title.is_empty() { fallback_title.trim().to_string() } else { title };
        Choice {
            page,
            title,
            notes,
            due: due.day(today()).map(format_date).unwrap_or_default(),
            link: uri.is_some(),
            uri: uri.unwrap_or_default(),
            error: None,
        }
    }

    /// Whether the day written is one: empty is no date, which is fine.
    pub fn due_ok(&self) -> bool {
        self.due.trim().is_empty() || parse_date(&self.due).is_some()
    }

    pub fn ready(&self) -> bool {
        !self.title.trim().is_empty() && self.due_ok()
    }
}

/// The task's title and notes from the words it is made from: the first line that has words
/// is the title (cut at 200 characters); words beyond it are kept whole as the notes.
pub fn title_and_notes(text: &str) -> (String, String) {
    let text = text.trim();
    let title: String = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default().chars().take(200).collect();
    let notes = if text.lines().filter(|l| !l.trim().is_empty()).count() > 1
        || title.chars().count() < text.lines().next().unwrap_or_default().trim().chars().count()
    {
        text.to_string()
    } else {
        String::new()
    };
    (title, notes)
}

/// What the Follow-up Task dialog asks the window to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Write the task and open it in the system's task list.
    Open,
    /// Write the task into a folder the person picks.
    Save,
    Cancel,
}

/// The dialog: the task to review, and the ways to send it on.
pub fn show(ctx: &egui::Context, choice: &mut Choice, t: &Tokens) -> Option<Act> {
    let backdrop = modal_backdrop(ctx, "follow-up-task-backdrop");
    let mut act = None;
    egui::Window::new(crate::tl_id!("ui.follow_up_task_title"))
        .collapsible(false)
        .resizable(false)
        .fixed_size(vec2(520.0, 0.0))
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            stay_above(ui, backdrop);
            ui.label(egui::RichText::new(crate::tl_id!("ui.follow_up_task_explainer")).size(11.5).color(t.muted));
            ui.add_space(6.0);
            let name = ui.label(egui::RichText::new(crate::tl_id!("ui.task_title")).strong().color(t.text));
            ui.add(egui::TextEdit::singleline(&mut choice.title).desired_width(f32::INFINITY)).labelled_by(name.id);
            ui.add_space(6.0);
            let name = ui.label(egui::RichText::new(crate::tl_id!("ui.task_due")).strong().color(t.text));
            ui.horizontal_wrapped(|ui| {
                let today = today();
                for due in Due::ALL.into_iter().filter(|d| *d != Due::Custom) {
                    let day = due.day(today).map(format_date).unwrap_or_default();
                    if ui.selectable_label(choice.due.trim() == day, crate::tl!(due.label())).clicked() {
                        choice.due = day;
                    }
                }
            });
            ui.add(egui::TextEdit::singleline(&mut choice.due).hint_text("2026-12-04").desired_width(140.0)).labelled_by(name.id);
            if !choice.due_ok() {
                ui.colored_label(t.warn, crate::tl_id!("ui.task_due_not_a_day"));
            } else if let Some(day) = parse_date(&choice.due) {
                let shown = notecraft_model::time::date_from_iso(&notecraft_model::time::iso_from_secs(day * 86_400)).unwrap_or_default();
                ui.label(egui::RichText::new(shown).small().color(t.muted));
            }
            ui.add_space(6.0);
            let name = ui.label(egui::RichText::new(crate::tl_id!("ui.task_notes")).strong().color(t.text));
            ui.add(egui::TextEdit::multiline(&mut choice.notes).desired_rows(3).desired_width(f32::INFINITY)).labelled_by(name.id);
            if !choice.uri.is_empty() {
                ui.add_space(4.0);
                ui.checkbox(&mut choice.link, crate::tl_id!("ui.task_link_back"));
                ui.add(egui::Label::new(egui::RichText::new(&choice.uri).small().monospace().color(t.muted)).truncate());
            }
            if let Some(error) = &choice.error {
                ui.colored_label(t.warn, error);
            }
            ui.add_space(8.0);
            let ready = choice.ready();
            ui.horizontal(|ui| {
                if !cfg!(target_arch = "wasm32") && modal_button_enabled(ui, t, crate::tl_id!("ui.task_open_in_task_list"), true, ready).clicked() {
                    act = Some(Act::Open);
                }
                if modal_button_enabled(ui, t, crate::tl_id!("ui.task_save_file"), false, ready).clicked() {
                    act = Some(Act::Save);
                }
                if modal_button(ui, t, crate::tl_id!("ui.cancel"), false).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    act = Some(Act::Cancel);
                }
            });
        });
    act
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn due_days_count_from_today_like_outlook_tasks() {
        // Monday 30 November 2026.
        let monday = parse_date("2026-11-30").expect("day");
        let on = |due: Due, from: i64| due.day(from).map(format_date);
        assert_eq!(on(Due::Today, monday).as_deref(), Some("2026-11-30"));
        assert_eq!(on(Due::Tomorrow, monday).as_deref(), Some("2026-12-01"));
        assert_eq!(on(Due::ThisWeek, monday).as_deref(), Some("2026-12-04"), "this Friday");
        assert_eq!(on(Due::NextWeek, monday).as_deref(), Some("2026-12-11"), "next week's Friday");
        assert_eq!(on(Due::NoDate, monday), None);
        assert_eq!(on(Due::Custom, monday).as_deref(), Some("2026-11-30"), "a day of your own starts on today");
        let saturday = monday + 5;
        assert_eq!(on(Due::ThisWeek, saturday).as_deref(), Some("2026-12-05"), "at the weekend this week is today");
        assert_eq!(on(Due::NextWeek, saturday).as_deref(), Some("2026-12-11"));
        let friday = monday + 4;
        assert_eq!(on(Due::ThisWeek, friday).as_deref(), Some("2026-12-04"));
    }

    #[test]
    fn the_first_line_is_the_title_and_more_lines_are_the_notes() {
        assert_eq!(title_and_notes("  Call the printer  "), ("Call the printer".into(), String::new()));
        let (title, notes) = title_and_notes("\nCall the printer\nAsk about paper\n");
        assert_eq!(title, "Call the printer");
        assert_eq!(notes, "Call the printer\nAsk about paper");
        let long = "x".repeat(250);
        let (title, notes) = title_and_notes(&long);
        assert_eq!(title.chars().count(), 200);
        assert_eq!(notes, long, "words cut from the title are kept in the notes");
    }

    #[test]
    fn a_task_needs_a_title_and_a_real_day_or_none() {
        let mut choice = Choice::new(PathBuf::from("/p"), "", "Budget", Due::NoDate, Some("notecraft:/a".into()));
        assert_eq!(choice.title, "Budget", "the page title when nothing is selected");
        assert!(choice.link && choice.due.is_empty() && choice.ready());
        choice.due = "next friday".into();
        assert!(!choice.ready());
        choice.due = "2026-12-04".into();
        assert!(choice.ready());
        choice.title = "  ".into();
        assert!(!choice.ready());
        let unlinked = Choice::new(PathBuf::from("/p"), "Pay", "Budget", Due::Today, None);
        assert!(!unlinked.link && unlinked.uri.is_empty());
    }
}
