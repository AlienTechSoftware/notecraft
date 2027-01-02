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
pub const ALL: [Sticker; 88] = [
    sticker!("star", "ui.sticker_star"),
    sticker!("heart", "ui.sticker_heart"),
    sticker!("check", "ui.sticker_check"),
    sticker!("smile", "ui.sticker_smile"),
    sticker!("sun", "ui.sticker_sun"),
    sticker!("lightbulb", "ui.sticker_lightbulb"),
    sticker!("warning", "ui.sticker_warning"),
    sticker!("question", "ui.sticker_question"),
    sticker!("flower", "ui.sticker_flower"),
    sticker!("trophy", "ui.sticker_trophy"),
    sticker!("rainbow", "ui.sticker_rainbow"),
    sticker!("pin", "ui.sticker_pin"),
    sticker!("hot-beverage", "ui.sticker_hot_beverage"),
    sticker!("pizza", "ui.sticker_pizza"),
    sticker!("red-apple", "ui.sticker_red_apple"),
    sticker!("shopping-cart", "ui.sticker_shopping_cart"),
    sticker!("alarm-clock", "ui.sticker_alarm_clock"),
    sticker!("umbrella", "ui.sticker_umbrella"),
    sticker!("wrapped-gift", "ui.sticker_wrapped_gift"),
    sticker!("birthday-cake", "ui.sticker_birthday_cake"),
    sticker!("key", "ui.sticker_key"),
    sticker!("shopping-bags", "ui.sticker_shopping_bags"),
    sticker!("briefcase", "ui.sticker_briefcase"),
    sticker!("bar-chart", "ui.sticker_bar_chart"),
    sticker!("calendar", "ui.sticker_calendar"),
    sticker!("memo", "ui.sticker_memo"),
    sticker!("handshake", "ui.sticker_handshake"),
    sticker!("money-bag", "ui.sticker_money_bag"),
    sticker!("office-building", "ui.sticker_office_building"),
    sticker!("laptop", "ui.sticker_laptop"),
    sticker!("pushpin", "ui.sticker_pushpin"),
    sticker!("chart-increasing", "ui.sticker_chart_increasing"),
    sticker!("stock", "ui.sticker_stock"),
    sticker!("bitcoin", "ui.sticker_bitcoin"),
    sticker!("bull-market", "ui.sticker_bull_market"),
    sticker!("bear-market", "ui.sticker_bear_market"),
    sticker!("red-trend-down", "ui.sticker_red_trend_down"),
    sticker!("books", "ui.sticker_books"),
    sticker!("pencil", "ui.sticker_pencil"),
    sticker!("graduation-cap", "ui.sticker_graduation_cap"),
    sticker!("abacus", "ui.sticker_abacus"),
    sticker!("globe-showing-europe-africa", "ui.sticker_globe_showing_europe_africa"),
    sticker!("backpack", "ui.sticker_backpack"),
    sticker!("triangular-ruler", "ui.sticker_triangular_ruler"),
    sticker!("test-tube", "ui.sticker_test_tube"),
    sticker!("microscope", "ui.sticker_microscope"),
    sticker!("open-book", "ui.sticker_open_book"),
    sticker!("teddy-bear", "ui.sticker_teddy_bear"),
    sticker!("rocket", "ui.sticker_rocket"),
    sticker!("balloon", "ui.sticker_balloon"),
    sticker!("kite", "ui.sticker_kite"),
    sticker!("unicorn", "ui.sticker_unicorn"),
    sticker!("robot", "ui.sticker_robot"),
    sticker!("puzzle-piece", "ui.sticker_puzzle_piece"),
    sticker!("ice-cream", "ui.sticker_ice_cream"),
    sticker!("soccer-ball", "ui.sticker_soccer_ball"),
    sticker!("party-popper", "ui.sticker_party_popper"),
    sticker!("house", "ui.sticker_house"),
    sticker!("couch-and-lamp", "ui.sticker_couch_and_lamp"),
    sticker!("potted-plant", "ui.sticker_potted_plant"),
    sticker!("bed", "ui.sticker_bed"),
    sticker!("door", "ui.sticker_door"),
    sticker!("bathtub", "ui.sticker_bathtub"),
    sticker!("teapot", "ui.sticker_teapot"),
    sticker!("shower", "ui.sticker_shower"),
    sticker!("framed-picture", "ui.sticker_framed_picture"),
    sticker!("cooking", "ui.sticker_cooking"),
    sticker!("mobile-phone", "ui.sticker_mobile_phone"),
    sticker!("desktop-computer", "ui.sticker_desktop_computer"),
    sticker!("satellite", "ui.sticker_satellite"),
    sticker!("floppy-disk", "ui.sticker_floppy_disk"),
    sticker!("battery", "ui.sticker_battery"),
    sticker!("electric-plug", "ui.sticker_electric_plug"),
    sticker!("satellite-antenna", "ui.sticker_satellite_antenna"),
    sticker!("gear", "ui.sticker_gear"),
    sticker!("keyboard", "ui.sticker_keyboard"),
    sticker!("optical-disk", "ui.sticker_optical_disk"),
    sticker!("server", "ui.sticker_server"),
    sticker!("cloud", "ui.sticker_cloud"),
    sticker!("mcp", "ui.sticker_mcp"),
    sticker!("llm", "ui.sticker_llm"),
    sticker!("rag", "ui.sticker_rag"),
    sticker!("safe", "ui.sticker_safe"),
    sticker!("bug-fix", "ui.sticker_bug_fix"),
    sticker!("aws", "ui.sticker_aws"),
    sticker!("azure", "ui.sticker_azure"),
    sticker!("chatgpt", "ui.sticker_chatgpt"),
    sticker!("claude", "ui.sticker_claude"),
];

/// The tabs above the gallery: each has its name and the range of `ALL` it shows.
pub const COLLECTIONS: &[(&str, std::ops::Range<usize>)] = &[
    ("ui.sticker_tab_shapes", 0..12),
    ("ui.sticker_tab_everyday", 12..22),
    ("ui.sticker_tab_business", 22..37),
    ("ui.sticker_tab_school", 37..47),
    ("ui.sticker_tab_kids", 47..57),
    ("ui.sticker_tab_home", 57..67),
    ("ui.sticker_tab_tech", 67..84),
    ("ui.sticker_tab_brands", 84..88),
];

/// The sticker called `id`.
pub fn find(id: &str) -> Option<&'static Sticker> {
    ALL.iter().find(|s| s.id == id)
}

/// The words for a catalog id held in `ALL` or `COLLECTIONS` (a sticker label or a tab name).
/// These ids come from the table, not a literal, so the i18n audit cannot check them one by one;
/// the catalog tests cover every one in every language.
pub fn text(id: &str) -> &'static str {
    crate::i18n::t_id(id)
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
            // Brand files are kept as exported, so they may start with an XML prolog or comment.
            assert!(text.contains("<svg") && text.contains("viewBox=\""), "{}", s.id);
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
