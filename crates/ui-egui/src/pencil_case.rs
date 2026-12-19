//! Draw > Pencil Case: the person's own pens, shapes, erasers and commands, in a case that floats over
//! the page. It is moved by its grip, stands up along the left or right edge of the window and lies
//! down along the top or bottom, and folds to one button that shows the tool in hand.
//!
//! The pens in it are copies: changing one leaves the Draw tab's rack as it was. The case is kept
//! in the settings, so it is the same in every notebook. This module is what the case holds and
//! where it stands; the window draws it (`app/pencil_case.rs`).

use crate::inkpad::Eraser;
use crate::ribbon_custom::Command;
use egui::{Pos2, Rect, Vec2, pos2};
use notecraft_ink::rack::Nib;
use notecraft_ink::shapes::Shape;

use notecraft_engine::{PENCIL_CASE_AUTO_FOLD_KEY, PENCIL_CASE_KEY, PENCIL_CASE_PLACE_KEY, PENCIL_CASE_SHOWN_KEY};

/// No case holds more than this; one longer than the window's edge scrolls. The engine's
/// `ink.pencil_case` command refuses a longer one.
pub const MOST_ITEMS: usize = notecraft_engine::PENCIL_CASE_MOST_ITEMS;
/// Let go this close to an edge of the window, the case goes against that edge.
pub const SNAP: f32 = 28.0;

/// One thing in the case.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    /// A pen of its own: one kind of pen in one colour and thickness.
    Pen(Nib),
    /// A shape, drawn with the pen in hand.
    Shape(Shape),
    Eraser(Eraser),
    /// A command, doing what its ribbon button does.
    Command(Command),
}

impl Item {
    /// `pen=<nib>`, `shape=<id>`, `eraser=<kind>` or `command=<id>`.
    pub fn write(self) -> String {
        match self {
            Item::Pen(nib) => format!("pen={}", nib.write()),
            Item::Shape(shape) => format!("shape={}", shape.id()),
            Item::Eraser(eraser) => format!("eraser={}", eraser.id()),
            Item::Command(command) => format!("command={}", command.id()),
        }
    }

    /// Reads one back; anything not understood is `None`, so it costs that item and not the case.
    pub fn parse(text: &str) -> Option<Item> {
        let (kind, value) = text.trim().split_once('=')?;
        match kind.trim() {
            "pen" => Nib::parse(value).map(Item::Pen),
            "shape" => Shape::parse(value).map(Item::Shape),
            "eraser" => Eraser::parse(value).map(Item::Eraser),
            "command" => Command::parse(value).map(Item::Command),
            _ => None,
        }
    }
}

/// The items as one line for the settings.
pub fn write(items: &[Item]) -> String {
    items.iter().map(|i| i.write()).collect::<Vec<_>>().join("|")
}

/// Reads the line back: unknown items are left out, and nothing is in it twice.
pub fn parse(text: &str) -> Vec<Item> {
    let mut items: Vec<Item> = Vec::new();
    for item in text.split('|').filter_map(Item::parse) {
        if !items.contains(&item) && items.len() < MOST_ITEMS {
            items.push(item);
        }
    }
    items
}

/// An edge of the window the case stands against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

impl Edge {
    fn id(self) -> &'static str {
        match self {
            Edge::Left => "left",
            Edge::Right => "right",
            Edge::Top => "top",
            Edge::Bottom => "bottom",
        }
    }

    fn parse(text: &str) -> Option<Edge> {
        [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom].into_iter().find(|e| e.id() == text.trim())
    }

    /// Along the left or right edge the case stands up; along the top or bottom it lies down.
    pub fn upright(self) -> bool {
        matches!(self, Edge::Left | Edge::Right)
    }
}

/// What came of putting something in the case.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Added {
    Added,
    AlreadyIn,
    Full,
}

/// The case: what it holds and where it stands.
#[derive(Clone, Debug, PartialEq)]
pub struct Case {
    pub items: Vec<Item>,
    pub shown: bool,
    pub open: bool,
    /// Standing up (its tools one above another) rather than lying down.
    pub vertical: bool,
    /// Its top left corner in the window; `None` until it is first put out.
    pub at: Option<Pos2>,
    /// The edge it was let go against, which it keeps to when it changes size.
    pub edge: Option<Edge>,
    pub auto_fold: bool,
    /// The case's pen in hand, if the pen in hand came from the case.
    pub in_hand: Option<usize>,
}

impl Case {
    /// The case as the settings keep it.
    pub fn load(get: impl Fn(&str) -> Option<String>) -> Case {
        let mut case = Case {
            items: parse(&get(PENCIL_CASE_KEY).unwrap_or_default()),
            shown: get(PENCIL_CASE_SHOWN_KEY).is_some_and(|v| v.trim() == "true"),
            open: true,
            vertical: false,
            at: None,
            edge: None,
            auto_fold: get(PENCIL_CASE_AUTO_FOLD_KEY).is_some_and(|v| v.trim() == "true"),
            in_hand: None,
        };
        let place = get(PENCIL_CASE_PLACE_KEY).unwrap_or_default();
        let fields: Vec<&str> = place.split(',').map(str::trim).collect();
        if let [x, y, way, edge, open] = fields.as_slice() {
            if let (Ok(x), Ok(y)) = (x.parse::<f32>(), y.parse::<f32>())
                && x.is_finite()
                && y.is_finite()
            {
                case.at = Some(pos2(x, y));
            }
            case.vertical = *way == "vertical";
            case.edge = Edge::parse(edge);
            case.open = *open != "folded";
        }
        case
    }

    /// The parameters of `ink.pencil_case` that keep the whole case.
    pub fn params(&self) -> [(&'static str, String); 4] {
        let place = match self.at {
            Some(at) => format!(
                "{:.0},{:.0},{},{},{}",
                at.x,
                at.y,
                if self.vertical { "vertical" } else { "horizontal" },
                self.edge.map_or("none", Edge::id),
                if self.open { "open" } else { "folded" }
            ),
            None => String::new(),
        };
        [("items", write(&self.items)), ("shown", self.shown.to_string()), ("place", place), ("auto_fold", self.auto_fold.to_string())]
    }

    /// Puts `item` at the end, unless it is in already or the case is full.
    pub fn add(&mut self, item: Item) -> Added {
        if self.items.contains(&item) {
            Added::AlreadyIn
        } else if self.items.len() >= MOST_ITEMS {
            Added::Full
        } else {
            self.items.push(item);
            Added::Added
        }
    }

    /// Takes the item at `i` out. The pen in hand stays in hand, wherever it now is.
    pub fn remove(&mut self, i: usize) {
        if i >= self.items.len() {
            return;
        }
        self.items.remove(i);
        self.in_hand = match self.in_hand {
            Some(h) if h == i => None,
            Some(h) if h > i => Some(h - 1),
            other => other,
        };
    }

    /// Moves the item at `from` so that it ends up at `to`; the pen in hand goes with it.
    pub fn shift(&mut self, from: usize, to: usize) {
        if from >= self.items.len() {
            return;
        }
        let to = to.min(self.items.len() - 1);
        let item = self.items.remove(from);
        self.items.insert(to, item);
        self.in_hand = self.in_hand.map(|h| {
            if h == from {
                to
            } else if from < h && h <= to {
                h - 1
            } else if to <= h && h < from {
                h + 1
            } else {
                h
            }
        });
    }

    /// The case's pen in hand.
    pub fn pen_in_hand(&self) -> Option<Nib> {
        match self.items.get(self.in_hand?)? {
            Item::Pen(nib) => Some(*nib),
            _ => None,
        }
    }
}

/// Where the case stands once let go at `at`: against the nearest edge within [`SNAP`], standing
/// up along the left or right and lying down along the top or bottom, or where it was let go,
/// the way it was, when no edge is that near. `size` is its size the way it is now.
pub fn settle(at: Pos2, size: Vec2, screen: Rect, vertical: bool) -> (Pos2, bool, Option<Edge>) {
    let gaps = [
        (at.x - screen.min.x, Edge::Left),
        (screen.max.x - (at.x + size.x), Edge::Right),
        (at.y - screen.min.y, Edge::Top),
        (screen.max.y - (at.y + size.y), Edge::Bottom),
    ];
    let nearest = gaps.into_iter().filter(|(gap, _)| *gap <= SNAP).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, edge)| edge);
    let Some(edge) = nearest else { return (fit(at, size, screen, None), vertical, None) };
    // Turned, it turns about its middle, so it stays where it was let go along the edge.
    let upright = edge.upright();
    if upright == vertical {
        return (fit(at, size, screen, Some(edge)), upright, Some(edge));
    }
    let middle = at + size / 2.0;
    let turned = egui::vec2(size.y, size.x);
    (fit(middle - turned / 2.0, turned, screen, Some(edge)), upright, Some(edge))
}

/// The case at `at` kept against `edge`, if it has one, and wholly inside the window.
pub fn fit(at: Pos2, size: Vec2, screen: Rect, edge: Option<Edge>) -> Pos2 {
    let mut at = at;
    match edge {
        Some(Edge::Left) => at.x = screen.min.x,
        Some(Edge::Right) => at.x = screen.max.x - size.x,
        Some(Edge::Top) => at.y = screen.min.y,
        Some(Edge::Bottom) => at.y = screen.max.y - size.y,
        None => {}
    }
    pos2(at.x.min(screen.max.x - size.x).max(screen.min.x), at.y.min(screen.max.y - size.y).max(screen.min.y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_ink::{Rgb, Tool};

    fn red() -> Nib {
        Nib::new(Tool::Pen, Rgb(0xd0, 0x21, 0x21), 30)
    }

    #[test]
    fn the_case_is_written_down_and_read_back() {
        let items = vec![Item::Pen(red()), Item::Eraser(Eraser::Small), Item::Command(Command::Lasso)];
        let line = write(&items);
        assert_eq!(line, "pen=pen:#d02121:30|eraser=small|command=lasso");
        assert_eq!(parse(&line), items);
        // A damaged item costs that item; a repeat is dropped.
        assert_eq!(parse("pen=pen:#d02121:30|eraser=huge|nonsense|command=lasso|pen=pen:#d02121:30"), vec![items[0], items[2]]);

        // A shape is kept by its name, and a shape that is not one is left out.
        let shapes = vec![Item::Shape(Shape::Cube), Item::Shape(Shape::Hexagon)];
        assert_eq!(write(&shapes), "shape=cube|shape=hexagon");
        assert_eq!(parse("shape=cube|shape=blob|shape=hexagon"), shapes);
        // Two pens of one kind in two colours are two things in the case.
        let blue = Nib::new(Tool::Pen, Rgb(0x18, 0x55, 0xc4), 30);
        assert_eq!(parse(&write(&[Item::Pen(red()), Item::Pen(blue)])).len(), 2);

        let mut case = Case::load(|_| None);
        assert!(case.items.is_empty(), "a new case is empty");
        assert!(!case.shown && case.open && case.at.is_none(), "a new case is put away, open, and not placed yet");
        case.items = items;
        case.shown = true;
        case.open = false;
        case.vertical = true;
        case.at = Some(pos2(12.4, 300.6));
        case.edge = Some(Edge::Left);
        case.auto_fold = true;
        // Kept by the command's parameters, read back by the settings they are kept in.
        let keys = [
            ("items", PENCIL_CASE_KEY),
            ("shown", PENCIL_CASE_SHOWN_KEY),
            ("place", PENCIL_CASE_PLACE_KEY),
            ("auto_fold", PENCIL_CASE_AUTO_FOLD_KEY),
        ];
        let kept: std::collections::HashMap<&str, String> =
            case.params().into_iter().filter_map(|(name, v)| keys.iter().find(|(n, _)| *n == name).map(|(_, key)| (*key, v))).collect();
        let back = Case::load(|k| kept.get(k).cloned());
        assert_eq!(back.at, Some(pos2(12.0, 301.0)), "kept to the whole point");
        assert_eq!(back, Case { at: Some(pos2(12.0, 301.0)), ..case });
    }

    #[test]
    fn the_pen_in_hand_stays_in_hand_as_the_case_is_rearranged() {
        let blue = Nib::new(Tool::Pen, Rgb(0x18, 0x55, 0xc4), 30);
        let mut case = Case::load(|_| None);
        for item in [Item::Pen(red()), Item::Command(Command::Ruler), Item::Pen(blue)] {
            assert_eq!(case.add(item), Added::Added);
        }
        assert_eq!(case.add(Item::Pen(red())), Added::AlreadyIn);
        case.in_hand = Some(2);
        case.shift(2, 0);
        assert_eq!((case.in_hand, case.pen_in_hand()), (Some(0), Some(blue)), "moved, the blue pen is still the one in hand");
        case.shift(1, 2);
        assert_eq!(case.items, vec![Item::Pen(blue), Item::Command(Command::Ruler), Item::Pen(red())]);
        assert_eq!(case.pen_in_hand(), Some(blue), "moving another past it leaves it in hand");
        case.in_hand = Some(2);
        case.shift(0, 2);
        assert_eq!((case.in_hand, case.pen_in_hand()), (Some(1), Some(red())), "the red pen moved up one as the blue went past it");
        case.remove(0);
        assert_eq!((case.in_hand, case.pen_in_hand()), (Some(0), Some(red())));
        case.remove(0);
        assert_eq!(case.in_hand, None, "taken out, it is out of the hand too");
        while case.items.len() < MOST_ITEMS {
            case.items.push(Item::Pen(Nib::new(Tool::Pen, Rgb(case.items.len() as u8, 0, 0), 30)));
        }
        assert_eq!(case.add(Item::Command(Command::Lasso)), Added::Full);
    }

    #[test]
    fn let_go_near_an_edge_the_case_goes_against_it_and_turns() {
        let screen = Rect::from_min_max(pos2(0.0, 0.0), pos2(1000.0, 800.0));
        let lying = egui::vec2(300.0, 50.0);
        // In the middle nothing changes.
        assert_eq!(settle(pos2(400.0, 300.0), lying, screen, false), (pos2(400.0, 300.0), false, None));
        assert_eq!(settle(pos2(400.0, 300.0), lying, screen, true), (pos2(400.0, 300.0), true, None));
        // Near the left edge it stands up against it, turned about its middle (170, 325).
        assert_eq!(settle(pos2(20.0, 300.0), lying, screen, false), (pos2(0.0, 175.0), true, Some(Edge::Left)));
        // Past the right edge it stands up against that one.
        assert_eq!(settle(pos2(900.0, 300.0), lying, screen, false), (pos2(950.0, 175.0), true, Some(Edge::Right)));
        // Near the bottom it lies along it; already lying, it is not turned.
        assert_eq!(settle(pos2(400.0, 740.0), lying, screen, false), (pos2(400.0, 750.0), false, Some(Edge::Bottom)));
        // Standing, at the top, it lies down, turned about its middle (425, 160).
        let standing = egui::vec2(50.0, 300.0);
        assert_eq!(settle(pos2(400.0, 10.0), standing, screen, true), (pos2(275.0, 0.0), false, Some(Edge::Top)));
        // Near two edges, the nearer wins: 5 from the left beats 20 from the top.
        assert_eq!(settle(pos2(5.0, 20.0), standing, screen, true), (pos2(0.0, 20.0), true, Some(Edge::Left)));
        // Hanging 30 past the bottom beats 10 from the left: it lies along the bottom.
        assert_eq!(settle(pos2(10.0, 780.0), lying, screen, false), (pos2(10.0, 750.0), false, Some(Edge::Bottom)));
        // Turned near a corner, it is still kept inside the window.
        let (at, upright, _) = settle(pos2(-40.0, 760.0), lying, screen, false);
        assert!(upright && at == pos2(0.0, 500.0), "turned up at the bottom left, it fits: {at:?}");
    }

    #[test]
    fn a_case_kept_against_an_edge_stays_against_it_when_it_changes_size() {
        let screen = Rect::from_min_max(pos2(0.0, 0.0), pos2(1000.0, 800.0));
        assert_eq!(fit(pos2(950.0, 100.0), egui::vec2(40.0, 40.0), screen, Some(Edge::Right)), pos2(960.0, 100.0));
        assert_eq!(fit(pos2(100.0, 750.0), egui::vec2(300.0, 60.0), screen, Some(Edge::Bottom)), pos2(100.0, 740.0));
        assert_eq!(fit(pos2(900.0, 900.0), egui::vec2(300.0, 60.0), screen, None), pos2(700.0, 740.0), "a free case is kept on the screen");
    }
}
