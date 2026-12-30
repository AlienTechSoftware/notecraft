//! The keyboard shortcuts, in one place (issue #1308).
//!
//! Each row is a key, the command it runs and the label menus and the ribbon show beside that
//! command. A key runs exactly what the ribbon button for the same command runs (it is turned into
//! the same [`Act`]), so the edit goes through the editor and its history the same way, and Undo
//! takes it back.
//!
//! The tag keys are the first rows here, as OneNote has them: Ctrl+1 to Ctrl+9 put To Do,
//! Important, Question, Remember for later, Definition, Highlight, Contact, Address and Phone number
//! on the lines picked, or take the tag off again. Ctrl+0 is not among them: it is the window's own
//! zoom back to normal (issue #377). The keys still read elsewhere in the window move into this
//! table one group at a time.
//!
//! A key matches only with exactly its own modifiers, so Ctrl+Alt+1 (Heading 1) is never taken for
//! Ctrl+1.

use egui::{InputState, Key, Modifiers};
use notecraft_model::Tag;

use crate::ribbon::Act;

/// What a shortcut asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Put a tag on the lines picked, or take it off.
    Tag(Tag),
}

impl Command {
    /// The ribbon's act for the same command, so a key and a click do the same thing.
    pub fn act(self) -> Act {
        match self {
            Command::Tag(tag) => Act::Tag(tag),
        }
    }
}

/// One shortcut: the modifiers and key, the label shown for it, and what it runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    pub modifiers: Modifiers,
    pub key: Key,
    pub label: &'static str,
    pub command: Command,
}

const fn tag(key: Key, label: &'static str, tag: Tag) -> Binding {
    Binding { modifiers: Modifiers::COMMAND, key, label, command: Command::Tag(tag) }
}

/// Every shortcut in this table.
pub const BINDINGS: &[Binding] = &[
    tag(Key::Num1, "Ctrl+1", Tag::ToDo),
    tag(Key::Num2, "Ctrl+2", Tag::Important),
    tag(Key::Num3, "Ctrl+3", Tag::Question),
    tag(Key::Num4, "Ctrl+4", Tag::Remember),
    tag(Key::Num5, "Ctrl+5", Tag::Definition),
    tag(Key::Num6, "Ctrl+6", Tag::Highlight),
    tag(Key::Num7, "Ctrl+7", Tag::Contact),
    tag(Key::Num8, "Ctrl+8", Tag::Address),
    tag(Key::Num9, "Ctrl+9", Tag::Phone),
];

/// The label shown beside a command, where it has a key.
pub fn label(command: Command) -> Option<&'static str> {
    BINDINGS.iter().find(|b| b.command == command).map(|b| b.label)
}

/// The keys for a tag, as menus and the ribbon show them.
pub fn tag_keys(tag: Tag) -> Option<&'static str> {
    label(Command::Tag(tag))
}

fn binding_of(event: &egui::Event) -> Option<&'static Binding> {
    match event {
        egui::Event::Key { key, pressed: true, modifiers, .. } => BINDINGS.iter().find(|b| b.key == *key && modifiers.matches_exact(b.modifiers)),
        _ => None,
    }
}

/// True while one of the table's keys is down in this frame's input.
pub fn pressed(input: &InputState) -> bool {
    input.events.iter().any(|e| binding_of(e).is_some())
}

/// Takes the first of the table's keys out of this frame's input and says what it asks for. A key
/// held down repeats: the repeat is taken too, so nothing else acts on it, but it runs nothing, so
/// holding Ctrl+1 tags the line once rather than on and off (review of #1308).
pub fn take(input: &mut InputState) -> Option<Command> {
    let at = input.events.iter().position(|e| binding_of(e).is_some())?;
    let event = input.events.remove(at);
    match event {
        egui::Event::Key { repeat: false, .. } => binding_of(&event).map(|b| b.command),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_event(key: Key, modifiers: Modifiers) -> egui::Event {
        egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
    }

    #[test]
    fn ctrl_and_a_digit_tags_as_the_ribbon_says() {
        for (key, want) in [(Key::Num1, Tag::ToDo), (Key::Num2, Tag::Important), (Key::Num3, Tag::Question), (Key::Num9, Tag::Phone)] {
            let mut input = InputState::default();
            input.events.push(key_event(key, Modifiers::COMMAND));
            assert_eq!(take(&mut input), Some(Command::Tag(want)));
            assert!(input.events.is_empty(), "the key is taken so nothing else acts on it");
        }
        assert_eq!(tag_keys(Tag::ToDo), Some("Ctrl+1"));
        assert_eq!(tag_keys(Tag::Website), None, "a tag with no key shows none");
    }

    #[test]
    fn a_held_key_runs_once() {
        let mut input = InputState::default();
        input.events.push(egui::Event::Key { key: Key::Num1, physical_key: None, pressed: true, repeat: true, modifiers: Modifiers::COMMAND });
        assert_eq!(take(&mut input), None, "a repeat runs nothing");
        assert!(input.events.is_empty(), "but it is taken, so nothing else acts on it");
    }

    #[test]
    fn other_modifiers_are_left_alone() {
        // Ctrl+Alt+1 is Heading 1, Alt+1 picks a pen, Ctrl+Shift+1 is not ours either.
        for modifiers in [Modifiers::COMMAND | Modifiers::ALT, Modifiers::ALT, Modifiers::COMMAND | Modifiers::SHIFT, Modifiers::NONE] {
            let mut input = InputState::default();
            input.events.push(key_event(Key::Num1, modifiers));
            assert!(!pressed(&input));
            assert_eq!(take(&mut input), None);
            assert_eq!(input.events.len(), 1, "the key stays for whoever owns it");
        }
    }

    #[test]
    fn every_key_is_in_the_table_once() {
        for (i, a) in BINDINGS.iter().enumerate() {
            for b in &BINDINGS[i + 1..] {
                assert!(!(a.key == b.key && a.modifiers == b.modifiers), "{} is bound twice", a.label);
                assert_ne!(a.command, b.command, "{:?} has two keys", a.command);
            }
        }
    }
}
