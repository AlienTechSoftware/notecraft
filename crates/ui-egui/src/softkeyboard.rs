//! What Android's soft keyboard sent, turned into egui events (issue #672).
//!
//! The APK's Java view (`android/java/.../InputView.java`) gives the keyboard a real editor
//! connection and queues what it sends as records separated by U+001E:
//!
//! - `p<text>`: the text being composed now. It becomes egui's IME preedit, which a text box
//!   shows at the caret until it is committed.
//! - `c<text>`: text committed at the caret. Typed straight in, it is ordinary text; ending a
//!   composition, it is the IME commit that replaces the composing text.
//! - `k<keycode>,<1|0>,<meta>`: a key pressed or released: Enter, Backspace, arrows.
//!
//! This module only decodes, so it runs and is tested on every platform.

use egui::{Event, ImeEvent, Key, Modifiers};

const SEPARATOR: char = '\u{1e}';

/// Whether a composition is open, carried from one frame's records to the next.
#[derive(Debug, Default)]
pub struct Decoder {
    composing: bool,
}

impl Decoder {
    /// The egui events for one batch of records, in the order the keyboard sent them.
    pub fn events(&mut self, records: &str) -> Vec<Event> {
        let mut events = Vec::new();
        for record in records.split(SEPARATOR) {
            let mut chars = record.chars();
            let Some(kind) = chars.next() else { continue };
            let payload = chars.as_str();
            match kind {
                'p' => {
                    self.composing = !payload.is_empty();
                    events.push(Event::Ime(ImeEvent::Preedit { text: payload.to_string(), active_range_chars: None }));
                }
                'c' if self.composing => {
                    self.composing = false;
                    events.push(Event::Ime(ImeEvent::Commit(payload.to_string())));
                }
                'c' if !payload.is_empty() => events.push(Event::Text(payload.to_string())),
                'k' => {
                    if let Some(event) = key_event(payload) {
                        events.push(event);
                    }
                }
                _ => {}
            }
        }
        events
    }

    /// The caret moved away: whatever was composing stays where it was typed.
    pub fn reset(&mut self) {
        self.composing = false;
    }
}

/// `<keycode>,<1|0>,<meta>` as an egui key event, for the keys egui names.
fn key_event(payload: &str) -> Option<Event> {
    let mut fields = payload.split(',');
    let code: i32 = fields.next()?.parse().ok()?;
    let pressed = fields.next()? == "1";
    let meta: i32 = fields.next().and_then(|m| m.parse().ok()).unwrap_or(0);
    let key = android_key(code)?;
    Some(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: modifiers(meta) })
}

/// Android's `KeyEvent.KEYCODE_*` values for the keys a soft keyboard sends.
fn android_key(code: i32) -> Option<Key> {
    Some(match code {
        19 => Key::ArrowUp,
        20 => Key::ArrowDown,
        21 => Key::ArrowLeft,
        22 => Key::ArrowRight,
        61 => Key::Tab,
        62 => Key::Space,
        66 | 160 => Key::Enter,
        67 => Key::Backspace,
        92 => Key::PageUp,
        93 => Key::PageDown,
        111 => Key::Escape,
        112 => Key::Delete,
        122 => Key::Home,
        123 => Key::End,
        _ => return None,
    })
}

/// Android's `KeyEvent.META_*` bits.
fn modifiers(meta: i32) -> Modifiers {
    const SHIFT: i32 = 0x1;
    const ALT: i32 = 0x2;
    const CTRL: i32 = 0x1000;
    const META: i32 = 0x10000;
    let ctrl = meta & CTRL != 0;
    Modifiers { alt: meta & ALT != 0, ctrl, shift: meta & SHIFT != 0, mac_cmd: false, command: ctrl || meta & META != 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn records(parts: &[&str]) -> String {
        parts.join("\u{1e}")
    }

    #[test]
    fn plain_text_is_typed_in() {
        let mut decoder = Decoder::default();
        assert_eq!(decoder.events("cHello"), vec![Event::Text("Hello".into())]);
    }

    #[test]
    fn a_composition_is_previewed_then_committed_once() {
        let mut decoder = Decoder::default();
        let events = decoder.events(&records(&["pn", "pni", "p\u{306b}", "c\u{306b}", "c "]));
        assert_eq!(
            events,
            vec![
                Event::Ime(ImeEvent::Preedit { text: "n".into(), active_range_chars: None }),
                Event::Ime(ImeEvent::Preedit { text: "ni".into(), active_range_chars: None }),
                Event::Ime(ImeEvent::Preedit { text: "\u{306b}".into(), active_range_chars: None }),
                Event::Ime(ImeEvent::Commit("\u{306b}".into())),
                Event::Text(" ".into()),
            ]
        );
    }

    #[test]
    fn a_cancelled_composition_leaves_nothing() {
        let mut decoder = Decoder::default();
        let events = decoder.events(&records(&["pwor", "p"]));
        assert_eq!(events.last(), Some(&Event::Ime(ImeEvent::Preedit { text: String::new(), active_range_chars: None })));
        // With nothing composing, an empty commit is not text.
        assert!(decoder.events("c").is_empty());
    }

    #[test]
    fn a_composition_carries_over_to_the_next_frame() {
        let mut decoder = Decoder::default();
        decoder.events("pswip");
        assert_eq!(decoder.events("cswipe"), vec![Event::Ime(ImeEvent::Commit("swipe".into()))]);
    }

    #[test]
    fn after_a_reset_committed_text_is_plain_text() {
        let mut decoder = Decoder::default();
        decoder.events("pabc");
        decoder.reset();
        assert_eq!(decoder.events("cx"), vec![Event::Text("x".into())]);
    }

    #[test]
    fn keys_keep_their_order_among_the_text() {
        let mut decoder = Decoder::default();
        let events = decoder.events(&records(&["ca", "k66,1,0", "k66,0,0", "cb", "k67,1,0"]));
        let enter = |pressed| Event::Key { key: Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
        assert_eq!(
            events,
            vec![
                Event::Text("a".into()),
                enter(true),
                enter(false),
                Event::Text("b".into()),
                Event::Key { key: Key::Backspace, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE },
            ]
        );
    }

    #[test]
    fn modifier_bits_are_read() {
        let mut decoder = Decoder::default();
        let events = decoder.events("k21,1,4097");
        let Some(Event::Key { key: Key::ArrowLeft, modifiers, .. }) = events.first() else { panic!("no arrow key: {events:?}") };
        assert!(modifiers.shift && modifiers.ctrl && modifiers.command && !modifiers.alt);
    }

    #[test]
    fn unknown_keys_and_records_are_dropped() {
        let mut decoder = Decoder::default();
        assert!(decoder.events(&records(&["k999,1,0", "x?", "", "k", "kfoo"])).is_empty());
    }
}
