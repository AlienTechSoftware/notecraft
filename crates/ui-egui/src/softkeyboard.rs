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

/// What the platform's keyboard is asked to do after a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Show,
    Hide,
    /// Start the keyboard afresh for a new caret, showing it if it was put away.
    Restart,
}

/// Frames after a tap lifts during which the caret settles into the block it landed in. A tap
/// has already started the keyboard afresh, so the move does not do it again.
const SETTLE_FRAMES: u8 = 3;

/// Decides, frame by frame, when the soft keyboard is shown, hidden or started afresh (issues
/// #727, #756).
///
/// When a tap moves the caret to another block, egui's focus is on no widget for a frame between
/// the old block and the new one. Taking each change of focus for a new text box restarted the
/// keyboard two or three times for one tap, and Samsung Keyboard put itself away under that: it
/// came up while the finger was held and went as it lifted. Here a tap starts the keyboard
/// afresh once, a frame with no focus while the keyboard is wanted changes nothing, and the
/// block the caret settles in after the tap is not a second restart.
#[derive(Debug, Default)]
pub struct Tracker {
    shown: bool,
    /// The widget that last had the keyboard.
    target: Option<egui::Id>,
    /// A finger or a button is down after a tap restarted the keyboard.
    touching: bool,
    /// Frames left for the caret to settle after the tap lifted.
    settling: u8,
}

impl Tracker {
    /// Whether the keyboard was wanted after the last frame.
    pub fn shown(&self) -> bool {
        self.shown
    }

    /// A finger or a button came down. With the keyboard up, the caret is about to move, so the
    /// keyboard starts afresh now, once.
    pub fn pressed(&mut self) -> Option<Request> {
        if !self.shown {
            return None;
        }
        self.touching = true;
        self.settling = SETTLE_FRAMES;
        Some(Request::Restart)
    }

    /// The finger or button lifted: the caret lands within the next few frames.
    pub fn lifted(&mut self) {
        self.touching = false;
    }

    /// After a frame: whether the window wants the keyboard, and the widget with the focus.
    pub fn frame(&mut self, wanted: bool, focus: Option<egui::Id>, keyboard_navigation: bool) -> Option<Request> {
        let request = if wanted != self.shown {
            Some(if wanted { Request::Show } else { Request::Hide })
        } else if wanted && focus.is_some() && focus != self.target && (self.settling == 0 || keyboard_navigation) {
            Some(Request::Restart)
        } else {
            None
        };
        self.shown = wanted;
        if focus.is_some() || !wanted {
            self.target = focus;
        }
        if !self.touching {
            self.settling = self.settling.saturating_sub(1);
        }
        request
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

    /// Issue #756: a tap that moves the caret to another block restarts the keyboard once and
    /// never hides it, though egui's focus is on nothing for a frame between the two blocks.
    #[test]
    fn a_tap_to_another_block_restarts_the_keyboard_once_and_keeps_it_up() {
        let (first, second) = (Some(egui::Id::new("block 0")), Some(egui::Id::new("block 2")));
        let mut keyboard = Tracker::default();
        assert_eq!(keyboard.frame(true, first, false), Some(Request::Show), "the caret asks for it");
        assert_eq!(keyboard.frame(true, first, false), None);
        let mut requests = vec![keyboard.pressed()];
        for _ in 0..30 {
            requests.push(keyboard.frame(true, first, false)); // the finger is held
        }
        keyboard.lifted();
        // As the harness saw it: no focus for the frame the tap lifts, then the new block.
        for focus in [None, second, second, second, second] {
            requests.push(keyboard.frame(true, focus, false));
        }
        let asked: Vec<Request> = requests.into_iter().flatten().collect();
        assert_eq!(asked, vec![Request::Restart], "one restart, and nothing hides it");
        assert!(keyboard.shown());
    }

    /// Moving the caret to another block without a tap (Enter, an arrow key) still starts the
    /// keyboard afresh, and losing the caret puts it away.
    #[test]
    fn a_new_block_without_a_tap_restarts_and_losing_the_caret_hides() {
        let (first, second) = (Some(egui::Id::new("block 0")), Some(egui::Id::new("block 1")));
        let mut keyboard = Tracker::default();
        assert_eq!(keyboard.pressed(), None, "a tap with the keyboard down asks nothing");
        keyboard.lifted();
        assert_eq!(keyboard.frame(true, first, false), Some(Request::Show));
        assert_eq!(keyboard.frame(true, None, false), None, "a frame with no focus changes nothing");
        assert_eq!(keyboard.frame(true, first, false), None, "the same block is not a new one");
        assert_eq!(keyboard.frame(true, second, false), Some(Request::Restart));
        assert_eq!(keyboard.frame(false, None, false), Some(Request::Hide));
        assert_eq!(keyboard.frame(true, first, false), Some(Request::Show), "and it comes back with the caret");
    }

    #[test]
    fn keyboard_navigation_restarts_during_tap_settling() {
        let first = Some(egui::Id::new("block 0"));
        let second = Some(egui::Id::new("block 1"));
        let third = Some(egui::Id::new("block 2"));
        let mut keyboard = Tracker::default();
        assert_eq!(keyboard.frame(true, first, false), Some(Request::Show));
        assert_eq!(keyboard.pressed(), Some(Request::Restart));
        keyboard.lifted();
        assert_eq!(keyboard.frame(true, second, false), None, "the tap already restarted");
        assert_eq!(keyboard.frame(true, third, true), Some(Request::Restart), "a subsequent key gets its own restart");
        assert_eq!(keyboard.frame(true, third, false), None);
    }

    #[test]
    fn unknown_keys_and_records_are_dropped() {
        let mut decoder = Decoder::default();
        assert!(decoder.events(&records(&["k999,1,0", "x?", "", "k", "kfoo"])).is_empty());
    }
}
