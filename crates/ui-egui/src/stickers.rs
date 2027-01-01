//! Insert > Stickers (issue #286, #1334): a gallery of pictures to put on a page, in tabs by
//! collection the way the emoji picker has its tabs.
//!
//! The Shapes collection is NoteCraft's own drawing, made for this project as plain SVG shapes
//! with no text and no fonts. The other collections are Fluent Color emoji by Microsoft, MIT
//! licensed (see `ATTRIBUTION.md`). Each sticker is a vector picture, so it stays sharp at any
//! size. A sticker put on a page is copied into the page's own folder, as any picture is, so the
//! page owns it in both formats and it opens anywhere; the gallery is only where it was chosen
//! from.

/// One sticker: the name its file is given on the page, its accessible name in English (as
/// the catalog has it, so `tl!` translates it), and its picture.
pub struct Sticker {
    pub id: &'static str,
    pub label: &'static str,
    pub svg: &'static [u8],
}

macro_rules! sticker {
    ($id:literal, $label:literal) => {
        Sticker { id: $id, label: $label, svg: include_bytes!(concat!("../../../assets/stickers/", $id, ".svg")) }
    };
}

/// The gallery, in the order it is shown: each collection's stickers run on together.
pub const ALL: [Sticker; 84] = [
    sticker!("star", "Star sticker"),
    sticker!("heart", "Heart sticker"),
    sticker!("check", "Check mark sticker"),
    sticker!("smile", "Smiling face sticker"),
    sticker!("sun", "Sun sticker"),
    sticker!("lightbulb", "Light bulb sticker"),
    sticker!("warning", "Warning sticker"),
    sticker!("question", "Question sticker"),
    sticker!("flower", "Flower sticker"),
    sticker!("trophy", "Trophy sticker"),
    sticker!("rainbow", "Rainbow sticker"),
    sticker!("pin", "Pin sticker"),
    sticker!("hot-beverage", "Hot beverage sticker"),
    sticker!("pizza", "Pizza sticker"),
    sticker!("red-apple", "Red apple sticker"),
    sticker!("shopping-cart", "Shopping cart sticker"),
    sticker!("alarm-clock", "Alarm clock sticker"),
    sticker!("umbrella", "Umbrella sticker"),
    sticker!("wrapped-gift", "Wrapped gift sticker"),
    sticker!("birthday-cake", "Birthday cake sticker"),
    sticker!("key", "Key sticker"),
    sticker!("shopping-bags", "Shopping bags sticker"),
    sticker!("briefcase", "Briefcase sticker"),
    sticker!("bar-chart", "Bar chart sticker"),
    sticker!("calendar", "Calendar sticker"),
    sticker!("memo", "Memo sticker"),
    sticker!("handshake", "Handshake sticker"),
    sticker!("money-bag", "Money bag sticker"),
    sticker!("office-building", "Office building sticker"),
    sticker!("laptop", "Laptop sticker"),
    sticker!("pushpin", "Pushpin sticker"),
    sticker!("chart-increasing", "Chart increasing sticker"),
    sticker!("stock", "Stock sticker"),
    sticker!("bitcoin", "Bitcoin sticker"),
    sticker!("bull-market", "Bull market sticker"),
    sticker!("bear-market", "Bear market sticker"),
    sticker!("red-trend-down", "Red trend down sticker"),
    sticker!("books", "Books sticker"),
    sticker!("pencil", "Pencil sticker"),
    sticker!("graduation-cap", "Graduation cap sticker"),
    sticker!("abacus", "Abacus sticker"),
    sticker!("globe-showing-europe-africa", "Globe sticker"),
    sticker!("backpack", "Backpack sticker"),
    sticker!("triangular-ruler", "Triangular ruler sticker"),
    sticker!("test-tube", "Test tube sticker"),
    sticker!("microscope", "Microscope sticker"),
    sticker!("open-book", "Open book sticker"),
    sticker!("teddy-bear", "Teddy bear sticker"),
    sticker!("rocket", "Rocket sticker"),
    sticker!("balloon", "Balloon sticker"),
    sticker!("kite", "Kite sticker"),
    sticker!("unicorn", "Unicorn sticker"),
    sticker!("robot", "Robot sticker"),
    sticker!("puzzle-piece", "Puzzle piece sticker"),
    sticker!("ice-cream", "Ice cream sticker"),
    sticker!("soccer-ball", "Soccer ball sticker"),
    sticker!("party-popper", "Party popper sticker"),
    sticker!("house", "House sticker"),
    sticker!("couch-and-lamp", "Couch and lamp sticker"),
    sticker!("potted-plant", "Potted plant sticker"),
    sticker!("bed", "Bed sticker"),
    sticker!("door", "Door sticker"),
    sticker!("bathtub", "Bathtub sticker"),
    sticker!("teapot", "Teapot sticker"),
    sticker!("shower", "Shower sticker"),
    sticker!("framed-picture", "Framed picture sticker"),
    sticker!("cooking", "Cooking sticker"),
    sticker!("mobile-phone", "Mobile phone sticker"),
    sticker!("desktop-computer", "Desktop computer sticker"),
    sticker!("satellite", "Satellite sticker"),
    sticker!("floppy-disk", "Floppy disk sticker"),
    sticker!("battery", "Battery sticker"),
    sticker!("electric-plug", "Electric plug sticker"),
    sticker!("satellite-antenna", "Satellite antenna sticker"),
    sticker!("gear", "Gear sticker"),
    sticker!("keyboard", "Keyboard sticker"),
    sticker!("optical-disk", "Optical disk sticker"),
    sticker!("server", "Server sticker"),
    sticker!("cloud", "Cloud sticker"),
    sticker!("mcp", "MCP sticker"),
    sticker!("llm", "LLM sticker"),
    sticker!("rag", "RAG sticker"),
    sticker!("safe", "Safe sticker"),
    sticker!("bug-fix", "Bug fix sticker"),
];

/// The tabs above the gallery: each has its name and the range of `ALL` it shows.
pub const COLLECTIONS: &[(&str, std::ops::Range<usize>)] =
    &[("Shapes", 0..12), ("Everyday", 12..22), ("Business", 22..37), ("School", 37..47), ("Kids", 47..57), ("Home", 57..67), ("Tech", 67..84)];

/// The sticker called `id`.
pub fn find(id: &str) -> Option<&'static Sticker> {
    ALL.iter().find(|s| s.id == id)
}

/// How wide a sticker is put on the page, in points: big enough to see, small enough to sit
/// beside the words. It can be resized like any picture.
pub const WIDTH: f32 = 96.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sticker_is_an_svg_picture_with_no_text_in_it() {
        for s in &ALL {
            let text = std::str::from_utf8(s.svg).expect("utf-8");
            assert!(text.starts_with("<svg") && text.contains("viewBox=\""), "{}", s.id);
            assert!(!text.contains("<text") && !text.contains("<image") && !text.contains("href"), "{}: shapes only", s.id);
            assert!(find(s.id).is_some());
        }
        let mut ids: Vec<&str> = ALL.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), ALL.len(), "every name once");
    }

    #[test]
    fn the_collections_cover_every_sticker_once_in_order() {
        let mut next = 0;
        for (_, range) in COLLECTIONS {
            assert_eq!(range.start, next, "the collections run on in order");
            next = range.end;
        }
        assert_eq!(next, ALL.len(), "the collections cover the gallery");
    }
}
