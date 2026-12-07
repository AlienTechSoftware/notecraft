//! Alt KeyTips for the ribbon (issue #515).
//!
//! Pressing and releasing Alt on its own, or F10, marks each ribbon tab with its letter. Typing
//! a tab's letter opens that tab and marks each of its commands with a key tip; typing a tip
//! presses that command, as a click would. Escape goes back one step: from the commands to the
//! tabs, and from the tabs to where the keyboard was before. A click anywhere, or Alt again,
//! puts the tips away. Holding Alt and pressing a tab's letter goes straight to that tab's
//! commands.
//!
//! The ribbon offers its commands here as it draws them ([`offer`]); the tips are worked out
//! from their names ([`assign`]) and drawn over the ribbon after it ([`paint`]). A tip presses
//! its command through egui's accessibility click, so the command does exactly what its click
//! does: a menu button opens its menu, a toggle toggles. Commands scrolled out of a narrow
//! ribbon are offered too, and the strip's scroll arrows have tips of their own.

use egui::{Context, Event, Id, Key, Modifiers, Rect};

/// How far the tips have gone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    #[default]
    Off,
    /// The tabs carry their letters.
    Tabs,
    /// The open tab's commands carry their tips.
    Commands,
}

/// What the window is asked to do after the keys of a frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Open this tab (its name, as [`crate::ribbon::tab_for_key`] gives it).
    Tab(&'static str),
    /// Open the File screen.
    File,
}

/// One command the ribbon drew this frame.
#[derive(Clone, Debug)]
struct Offer {
    id: Id,
    rect: Rect,
    /// The part of the ribbon it is seen in: a command scrolled away is not marked.
    clip: Rect,
    label: String,
    /// Pressing it leaves the tips up (the ribbon's scroll arrows).
    keep: bool,
}

#[derive(Clone, Debug, Default)]
struct State {
    level: Level,
    /// The letters typed so far of a command's tip.
    typed: String,
    /// The widget that had the keyboard before the tips came up.
    return_focus: Option<Id>,
    /// Alt is down, and nothing else has been pressed with it yet.
    alt_alone: bool,
    alt_down: bool,
    /// The commands offered in the last frame finished, and in this one.
    last: Vec<Offer>,
    this: Vec<Offer>,
}

fn state_id() -> Id {
    Id::new("notecraft-keytips")
}

fn with<R>(ctx: &Context, f: impl FnOnce(&mut State) -> R) -> R {
    ctx.data_mut(|d| f(d.get_temp_mut_or_default::<State>(state_id())))
}

/// How far the tips have gone now.
pub fn level(ctx: &Context) -> Level {
    ctx.data(|d| d.get_temp::<State>(state_id()).map(|s| s.level).unwrap_or_default())
}

/// The KeyTips chord is plain Alt, not a modified application shortcut.
pub fn plain_alt(modifiers: Modifiers) -> bool {
    modifiers == Modifiers::ALT
}

/// Whether the tabs show their letters: the tips are up at the tabs, or plain Alt is held.
pub fn tab_letters_shown(ctx: &Context) -> bool {
    level(ctx) == Level::Tabs || ctx.input(|i| plain_alt(i.modifiers))
}

/// The ribbon drew a command, with this name: it gets a tip while the commands carry theirs.
pub fn offer(ui: &egui::Ui, response: &egui::Response, label: &str) {
    add(ui, response, label, false);
}

/// The same, for a command that leaves the tips up once pressed.
pub fn offer_keeping(ui: &egui::Ui, response: &egui::Response, label: &str) {
    add(ui, response, label, true);
}

fn add(ui: &egui::Ui, response: &egui::Response, label: &str, keep: bool) {
    if label.trim().is_empty() || !response.sense.senses_click() || !ui.is_enabled() {
        return;
    }
    let ctx = ui.ctx();
    if level(ctx) != Level::Commands {
        return;
    }
    let offer = Offer { id: response.id, rect: response.rect, clip: ui.clip_rect(), label: label.to_string(), keep };
    with(ctx, |s| s.this.push(offer));
}

/// The tip of each name, in order: a name whose first letter no other name shares gets that
/// letter; names that share one get that letter and another of their own, and, failing that,
/// a digit. Every tip uses keys the input router accepts, and none starts another.
pub fn assign(labels: &[String]) -> Vec<String> {
    // Keep 0 free for the fallback group, including labels written entirely in
    // scripts that have no corresponding egui letter keys.
    let initial = |label: &str| label.chars().find(char::is_ascii_alphanumeric).map(|c| c.to_ascii_uppercase()).filter(|c| *c != '0');
    let keys = ('0'..='9').chain('A'..='Z');
    let mut tips: Vec<Option<String>> = vec![None; labels.len()];
    let mut taken: Vec<String> = Vec::new();
    let clashes = |tip: &str, taken: &[String]| taken.iter().any(|t| t.starts_with(tip) || tip.starts_with(t.as_str()));
    // A letter shared by several names stands for none of them alone.
    let mut count = std::collections::HashMap::<char, usize>::new();
    for label in labels {
        if let Some(first) = initial(label) {
            *count.entry(first).or_default() += 1;
        }
    }
    for (i, label) in labels.iter().enumerate() {
        let Some(first) = initial(label) else { continue };
        let tip = first.to_string();
        if count[&first] == 1 && !clashes(&tip, &taken) {
            taken.push(tip.clone());
            tips[i] = Some(tip);
        }
    }
    for (i, label) in labels.iter().enumerate() {
        if tips[i].is_some() {
            continue;
        }
        let Some(first) = initial(label) else { continue };
        let seconds = label.chars().filter(char::is_ascii_alphanumeric).skip(1).map(|c| c.to_ascii_uppercase());
        let ordinary = ('1'..='9').chain('A'..='Z').chain(std::iter::once('0'));
        let tip = seconds.chain(ordinary).map(|second| format!("{first}{second}")).find(|tip| !clashes(tip, &taken));
        if let Some(tip) = tip {
            taken.push(tip.clone());
            tips[i] = Some(tip);
        }
    }
    let mut fallback = keys.clone().flat_map(|first| keys.clone().map(move |second| format!("0{first}{second}")));
    for (tip, label) in tips.iter_mut().zip(labels) {
        if tip.is_none() && label.chars().any(char::is_alphanumeric) {
            *tip = fallback.next();
        }
    }
    tips.into_iter().map(Option::unwrap_or_default).collect()
}

/// Presses the command, as a click would, and brings it into view first when the ribbon is
/// scrolled away from it.
fn click(ctx: &Context, id: Id) {
    let request = |action| {
        Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
            action,
            target_tree: egui::accesskit::TreeId::ROOT,
            target_node: id.accesskit_id(),
            data: None,
        })
    };
    ctx.input_mut(|i| {
        i.events.push(request(egui::accesskit::Action::ScrollIntoView));
        i.events.push(request(egui::accesskit::Action::Click));
    });
}

/// The letter a key stands for, if it is a letter or a digit.
fn key_char(key: Key) -> Option<char> {
    let name = key.name();
    let mut chars = name.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_alphanumeric() => Some(c.to_ascii_uppercase()),
        _ => None,
    }
}

/// Puts the tips away and gives the keyboard back.
pub fn close(ctx: &Context) {
    let back = with(ctx, |s| {
        s.level = Level::Off;
        s.typed.clear();
        s.return_focus.take()
    });
    if let Some(id) = back {
        ctx.memory_mut(|m| m.request_focus(id));
    }
}

/// Give a modal exclusive keyboard ownership, without returning focus to the page.
pub fn suspend(ctx: &Context) {
    with(ctx, |s| {
        if s.level != Level::Off || s.alt_down || s.alt_alone {
            *s = State::default();
        }
    });
}

fn open(ctx: &Context, level: Level) {
    let focus = ctx.memory(|m| m.focused());
    with(ctx, |s| {
        if s.level == Level::Off {
            s.return_focus = focus;
        }
        s.level = level;
        s.typed.clear();
        s.this.clear();
    });
}

/// Reads this frame's keys before the ribbon is drawn. `tab_for_key` names the tab a letter
/// opens, among those shown now. While the tips are up, the keys they use go to them and not to
/// the page.
pub fn begin_frame(ctx: &Context, tab_for_key: impl Fn(char) -> Option<&'static str>) -> Option<Step> {
    let (modifiers, events, pointer, focused) = ctx.input(|i| (i.modifiers, i.events.clone(), i.pointer.any_pressed(), i.focused));
    let alt_held = modifiers.alt;
    let alt = plain_alt(modifiers);
    with(ctx, |s| {
        s.last = std::mem::take(&mut s.this);
    });
    let mut step = None;

    // Alt pressed and released alone brings the tips up, or puts them away.
    let pressed_with_alt = events.iter().any(|e| matches!(e, Event::Key { pressed: true, .. } | Event::Text(_)));
    let used_alt = events.iter().any(|e| match e {
        Event::Key { modifiers, pressed: true, .. } => modifiers.alt,
        Event::ModifiersChanged(modifiers) => modifiers.alt && !plain_alt(*modifiers),
        _ => false,
    });
    let alt_tap = with(ctx, |s| {
        let mut tap = false;
        if alt_held && !s.alt_down {
            s.alt_alone = alt;
        }
        if alt_held && (!alt || pressed_with_alt || pointer || !focused) {
            s.alt_alone = false;
        }
        if !alt_held {
            tap = s.alt_down && s.alt_alone && !used_alt && focused && !pointer;
            s.alt_alone = false;
        }
        s.alt_down = alt_held;
        tap
    });
    if alt_tap {
        if level(ctx) == Level::Off {
            open(ctx, Level::Tabs);
        } else {
            close(ctx);
        }
    }
    if pointer || !focused {
        close(ctx);
        return None;
    }
    let mut consumed = vec![false; events.len()];
    let mut capture_tail = false;
    for (index, event) in events.iter().enumerate() {
        let Event::Key { key, pressed, repeat, modifiers, .. } = event else {
            consumed[index] = (level(ctx) != Level::Off || capture_tail) && matches!(event, Event::Text(_) | Event::Ime(_));
            continue;
        };
        // A chord may press its letter and release Alt before the next frame.
        // Recognize the letter using its event's modifier state, not the final state.
        if *pressed
            && !repeat
            && plain_alt(*modifiers)
            && let Some(letter) = key_char(*key)
        {
            if letter == 'F' {
                close(ctx);
                step = Some(Step::File);
            } else if let Some(tab) = tab_for_key(letter) {
                open(ctx, Level::Commands);
                step = Some(Step::Tab(tab));
            } else {
                continue;
            }
            consumed[index] = true;
            capture_tail = true;
            continue;
        }
        if *key == Key::F10 && modifiers.is_none() {
            if *pressed && !repeat {
                if level(ctx) == Level::Off {
                    open(ctx, Level::Tabs);
                } else {
                    close(ctx);
                    capture_tail = true;
                }
            }
            consumed[index] = true;
            continue;
        }
        if modifiers.ctrl || modifiers.command || modifiers.alt || (level(ctx) == Level::Off && !capture_tail) {
            continue;
        }
        consumed[index] = true;
        if !pressed || step.is_some() || level(ctx) == Level::Off {
            // The commands of a tab selected this frame have not been drawn yet.
            continue;
        }
        if *key == Key::Escape {
            if level(ctx) == Level::Commands {
                with(ctx, |s| {
                    s.level = Level::Tabs;
                    s.typed.clear();
                });
            } else {
                close(ctx);
                capture_tail = true;
            }
            continue;
        }
        let Some(letter) = key_char(*key) else { continue };
        match level(ctx) {
            Level::Tabs => {
                if letter == 'F' {
                    close(ctx);
                    step = Some(Step::File);
                    capture_tail = true;
                } else if let Some(tab) = tab_for_key(letter) {
                    with(ctx, |s| {
                        s.level = Level::Commands;
                        s.typed.clear();
                    });
                    step = Some(Step::Tab(tab));
                }
            }
            Level::Commands => {
                let (offers, typed) = with(ctx, |s| (s.last.clone(), format!("{}{letter}", s.typed)));
                let labels: Vec<String> = offers.iter().map(|o| o.label.clone()).collect();
                let tips = assign(&labels);
                if let Some(at) = tips.iter().position(|t| *t == typed) {
                    let (id, keep) = (offers[at].id, offers[at].keep);
                    with(ctx, |s| {
                        s.typed.clear();
                        if !keep {
                            s.level = Level::Off;
                            s.return_focus = None;
                        }
                    });
                    click(ctx, id);
                    capture_tail = true;
                } else if tips.iter().any(|t| t.starts_with(&typed)) {
                    with(ctx, |s| s.typed = typed);
                }
            }
            Level::Off => {}
        }
    }
    // Suppress the actual tip input, including the Text/IME events paired with
    // it, without stealing editor input queued before F10 opened the tips.
    if consumed.iter().any(|used| *used) {
        ctx.input_mut(|i| {
            let mut flags = consumed.into_iter();
            i.events.retain(|_| !flags.next().unwrap_or(false));
        });
    }
    step
}

/// The tips of the commands offered this frame, where they are drawn: for tests and the
/// control protocol.
pub fn shown(ctx: &Context) -> Vec<(String, String)> {
    let offers = ctx.data(|d| d.get_temp::<State>(state_id()).map(|s| s.this).unwrap_or_default());
    let labels: Vec<String> = offers.iter().map(|o| o.label.clone()).collect();
    labels.iter().cloned().zip(assign(&labels)).collect()
}

/// Draws the tips over the commands offered this frame. Call after the ribbon is drawn.
pub fn paint(ctx: &Context, t: &crate::theme::Tokens) {
    if level(ctx) != Level::Commands {
        return;
    }
    let (offers, typed) = ctx.data(|d| d.get_temp::<State>(state_id()).map(|s| (s.this, s.typed)).unwrap_or_default());
    let labels: Vec<String> = offers.iter().map(|o| o.label.clone()).collect();
    let tips = assign(&labels);
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::new("keytips-layer")));
    let font = egui::FontId::monospace(11.0);
    for (offer, tip) in offers.iter().zip(&tips) {
        if tip.is_empty() || !tip.starts_with(typed.as_str()) || !offer.clip.contains(offer.rect.center()) {
            continue;
        }
        // A tall command carries its tip under its picture, as the tabs do; a one-line row
        // carries it over its icon at the start, so the name stays readable.
        let at = if offer.rect.height() < 30.0 {
            egui::pos2(offer.rect.left() + 12.0, offer.rect.center().y)
        } else {
            egui::pos2(offer.rect.center().x, offer.rect.bottom() - 7.0)
        };
        badge(&painter, at, tip, &font, t);
    }
}

/// One tip: the letters in a small tag, in the window's accent colour.
pub fn badge(painter: &egui::Painter, at: egui::Pos2, tip: &str, font: &egui::FontId, t: &crate::theme::Tokens) {
    let galley = painter.layout_no_wrap(tip.to_string(), font.clone(), t.panel);
    let rect = Rect::from_center_size(at, galley.size() + egui::vec2(8.0, 3.0));
    painter.rect_filled(rect, 3.0, t.accent);
    painter.rect_stroke(rect, 3.0, egui::Stroke::new(1.0, t.panel), egui::StrokeKind::Outside);
    painter.galley(rect.center() - galley.size() / 2.0, galley, t.panel);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_name_alone_with_its_letter_gets_that_letter() {
        assert_eq!(assign(&names(&["Paste", "Cut", "Bold"])), ["P", "C", "B"]);
    }

    #[test]
    fn names_that_share_a_letter_get_a_second_one() {
        let tips = assign(&names(&["Bold", "Bullets", "Italic", "Bold again"]));
        assert_eq!(tips[2], "I");
        assert_eq!(tips[0], "BO");
        assert_eq!(tips[1], "BU");
        assert_eq!(tips[3], "BL", "O is taken by the first Bold, so its next letter");
    }

    #[test]
    fn no_tip_starts_another_and_every_command_has_one() {
        let labels: Vec<String> = (0..30).map(|i| format!("Same {i}")).collect();
        let tips = assign(&labels);
        assert!(tips.iter().all(|t| !t.is_empty()), "{tips:?}");
        for (i, a) in tips.iter().enumerate() {
            for (j, b) in tips.iter().enumerate() {
                assert!(i == j || !b.starts_with(a.as_str()), "{a} starts {b}");
            }
        }
    }

    #[test]
    fn localized_names_get_only_pressable_tips() {
        let tips = assign(&names(&["Épingler", "نسخ", "貼り付け", "コピー", "0 Preset", "Pause"]));
        assert!(tips.iter().all(|tip| !tip.is_empty() && tip.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())));
        for (i, a) in tips.iter().enumerate() {
            assert!(tips.iter().enumerate().all(|(j, b)| i == j || !b.starts_with(a.as_str())));
        }
    }

    #[test]
    fn modified_alt_shortcuts_do_not_open_file_or_leave_tips_active() {
        let ctx = Context::default();
        for modifiers in [Modifiers::ALT | Modifiers::SHIFT, Modifiers::ALT | Modifiers::CTRL] {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    // egui 0.37 takes the held modifiers from this event, not a field of the input.
                    events: vec![
                        Event::ModifiersChanged(modifiers),
                        Event::Key { key: Key::F, physical_key: None, pressed: true, repeat: false, modifiers },
                    ],
                    ..Default::default()
                },
                |_| {
                    assert_eq!(begin_frame(&ctx, |_| None), None);
                    assert_eq!(level(&ctx), Level::Off);
                    assert!(ctx.input(|input| input.key_pressed(Key::F)), "the application's shortcut still has the key");
                },
            );
            frame.textures_delta.clear();
            let mut frame = ctx.run_ui(egui::RawInput::default(), |_| {
                assert_eq!(begin_frame(&ctx, |_| None), None);
                assert_eq!(level(&ctx), Level::Off);
            });
            frame.textures_delta.clear();
        }
    }

    fn key_event(key: Key, modifiers: Modifiers) -> Event {
        Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
    }

    #[test]
    fn alt_chord_uses_the_key_event_even_if_alt_was_released_in_the_same_frame() {
        let ctx = Context::default();
        let tab = |letter| (letter == 'H').then_some("Home");
        let mut frame = ctx.run_ui(egui::RawInput { events: vec![Event::ModifiersChanged(Modifiers::ALT)], ..Default::default() }, |_| {
            assert_eq!(begin_frame(&ctx, tab), None);
            assert_eq!(level(&ctx), Level::Off);
        });
        frame.textures_delta.clear();
        let mut frame = ctx.run_ui(
            egui::RawInput { events: vec![key_event(Key::H, Modifiers::ALT), Event::ModifiersChanged(Modifiers::NONE)], ..Default::default() },
            |_| {
                assert_eq!(begin_frame(&ctx, tab), Some(Step::Tab("Home")));
                assert_eq!(level(&ctx), Level::Commands);
                assert!(!ctx.input(|input| input.key_pressed(Key::H)));
            },
        );
        frame.textures_delta.clear();
    }

    #[test]
    fn opening_tips_with_f10_routes_later_keys_without_stealing_earlier_text() {
        let ctx = Context::default();
        let mut frame = ctx.run_ui(
            egui::RawInput {
                events: vec![
                    Event::Text("a".into()),
                    key_event(Key::F10, Modifiers::NONE),
                    key_event(Key::H, Modifiers::NONE),
                    Event::Text("h".into()),
                ],
                ..Default::default()
            },
            |_| {
                assert_eq!(begin_frame(&ctx, |letter| (letter == 'H').then_some("Home")), Some(Step::Tab("Home")));
                assert_eq!(level(&ctx), Level::Commands);
                ctx.input(|input| {
                    assert!(input.events.contains(&Event::Text("a".into())));
                    assert!(!input.events.contains(&Event::Text("h".into())));
                    assert!(!input.key_pressed(Key::F10) && !input.key_pressed(Key::H));
                });
            },
        );
        frame.textures_delta.clear();
    }

    #[test]
    fn composition_is_suppressed_only_while_tips_are_active() {
        let ctx = Context::default();
        let input = || egui::RawInput { events: vec![Event::Ime(egui::ImeEvent::Commit("あ".into()))], ..Default::default() };
        let tab = |_| None;
        let mut inactive = ctx.run_ui(input(), |_| {
            begin_frame(&ctx, tab);
            assert!(ctx.input(|input| input.events.iter().any(|e| matches!(e, Event::Ime(_)))));
        });
        inactive.textures_delta.clear();
        let mut active = ctx.run_ui(input(), |_| {
            open(&ctx, Level::Tabs);
            begin_frame(&ctx, tab);
            assert!(ctx.input(|input| input.events.iter().all(|e| !matches!(e, Event::Ime(_)))));
        });
        active.textures_delta.clear();
    }

    #[test]
    fn names_with_no_letter_get_no_tip() {
        assert_eq!(assign(&names(&["", "Undo"])), ["", "U"]);
    }
}
