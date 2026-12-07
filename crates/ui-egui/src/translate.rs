//! Review > Translate (issue #521): the words selected, or a whole page, in another language.
//!
//! NoteCraft has no translation service of its own and sends nothing anywhere by itself. The
//! person names a service that speaks the LibreTranslate interface (a public one, or one they run
//! themselves), and the words go to it only when they press Translate in the dialog, which names
//! the service first. The translation is shown before anything changes: the selection can then be
//! replaced, or a translated copy of the page made beside the original, which is left as it was.
//!
//! This module holds the parts that need no window: the languages offered, which words of a page
//! are sent and where their translation goes back, and the request itself.

use notecraft_formats::markdown::{Block, Span};
use std::time::Duration;

/// The setting that holds the service's address, and the one for its key, if it needs one.
pub const SERVICE_SETTING: &str = "translate_service";
pub const KEY_SETTING: &str = "translate_key";
/// The setting that holds the language last translated into.
pub const TARGET_SETTING: &str = "translate_target";

/// The languages offered to translate into: the code the service is sent, and the language's
/// own name for itself, so a reader finds theirs whatever language NoteCraft is shown in.
pub const LANGUAGES: [(&str, &str); 24] = [
    ("ar", "العربية"),
    ("zh", "中文"),
    ("cs", "Čeština"),
    ("da", "Dansk"),
    ("nl", "Nederlands"),
    ("en", "English"),
    ("fi", "Suomi"),
    ("fr", "Français"),
    ("de", "Deutsch"),
    ("el", "Ελληνικά"),
    ("he", "עברית"),
    ("hi", "हिन्दी"),
    ("id", "Bahasa Indonesia"),
    ("it", "Italiano"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("fa", "فارسی"),
    ("pl", "Polski"),
    ("pt", "Português"),
    ("ru", "Русский"),
    ("es", "Español"),
    ("sv", "Svenska"),
    ("tr", "Türkçe"),
    ("uk", "Українська"),
];

/// The language's own name, for a code in [`LANGUAGES`].
pub fn language_name(code: &str) -> &'static str {
    LANGUAGES.iter().find(|(c, _)| *c == code).map_or("English", |(_, name)| name)
}

/// The service's address, tidied, when it is one words can be sent to: `https`, or `http` on
/// this computer (a service run locally).
pub fn service(typed: &str) -> Option<String> {
    let typed = typed.trim().trim_end_matches('/');
    let (scheme, rest) = typed.split_once("://")?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let name = host.rsplit_once(':').map_or(host, |(name, port)| if port.chars().all(|c| c.is_ascii_digit()) { name } else { host });
    if name.is_empty() || host.contains('@') || typed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let local = matches!(name, "localhost" | "127.0.0.1" | "[::1]");
    match scheme.to_ascii_lowercase().as_str() {
        "https" if name.contains('.') || local => Some(typed.to_string()),
        "http" if local => Some(typed.to_string()),
        _ => None,
    }
}

/// The host a service address names, as the dialog shows it before anything is sent.
pub fn host(service: &str) -> &str {
    service.split_once("://").map_or(service, |(_, rest)| rest).split(['/', '?', '#']).next().unwrap_or("")
}

/// Where one piece of a page's words is: a block, and a table cell in it when it is a table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub block: usize,
    /// (row, column), row 0 the heading.
    pub cell: Option<(usize, usize)>,
}

fn words(spans: &[Span]) -> String {
    spans.iter().map(|s| s.text.as_str()).collect()
}

fn has_inline_object(spans: &[Span]) -> bool {
    spans.iter().any(|span| span.image.is_some() || span.math || span.code)
}

/// The words of a page to send, in order, each with where it goes back. Code, equations,
/// pictures and drawings are not words to translate, and blocks with no words are left out.
pub fn pieces(blocks: &[Block]) -> Vec<(Slot, String)> {
    let mut out = Vec::new();
    let mut push = |slot: Slot, spans: &[Span]| {
        // Word order can change. Do not send a paragraph or cell whose inline
        // objects could not be put back in their original positions.
        if has_inline_object(spans) {
            return;
        }
        let text = words(spans);
        if text.chars().any(char::is_alphabetic) {
            out.push((slot, text));
        }
    };
    for (i, block) in blocks.iter().enumerate() {
        match block {
            Block::Heading { spans, .. } | Block::Paragraph(spans, _) | Block::Quote(spans, _) | Block::Item { spans, .. } => {
                push(Slot { block: i, cell: None }, spans)
            }
            Block::Table { head, rows, .. } => {
                for (c, cell) in head.iter().enumerate() {
                    push(Slot { block: i, cell: Some((0, c)) }, cell);
                }
                for (r, row) in rows.iter().enumerate() {
                    for (c, cell) in row.iter().enumerate() {
                        push(Slot { block: i, cell: Some((r + 1, c)) }, cell);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// The words translated, in one span. Words that all had one look keep it (a bold heading stays
/// bold); words of mixed looks become plain, since the translation does not keep their order.
fn translated(spans: &[Span], text: &str) -> Vec<Span> {
    if has_inline_object(spans) {
        return spans.to_vec();
    }
    let mut look = spans.first().cloned().unwrap_or_default();
    let same = spans.iter().all(|s| Span { text: String::new(), ..s.clone() } == Span { text: String::new(), ..look.clone() });
    if !same {
        look = Span::default();
    }
    look.text = text.to_string();
    vec![look]
}

/// The page with each piece's translation put back where it came from.
pub fn put_back(blocks: &[Block], slots: &[Slot], texts: &[String]) -> Vec<Block> {
    let mut out = blocks.to_vec();
    for (slot, text) in slots.iter().zip(texts) {
        let Some(block) = out.get_mut(slot.block) else { continue };
        match (block, slot.cell) {
            (Block::Heading { spans, .. } | Block::Paragraph(spans, _) | Block::Quote(spans, _) | Block::Item { spans, .. }, None) => {
                *spans = translated(spans, text);
            }
            (Block::Table { head, .. }, Some((0, c))) => {
                if let Some(cell) = head.get_mut(c) {
                    *cell = translated(cell, text);
                }
            }
            (Block::Table { rows, .. }, Some((r, c))) => {
                if let Some(cell) = rows.get_mut(r - 1).and_then(|row| row.get_mut(c)) {
                    *cell = translated(cell, text);
                }
            }
            _ => {}
        }
    }
    out
}

/// What the service answered, read from its JSON: one translation for each piece sent.
pub fn read_answer(answer: &serde_json::Value, sent: usize) -> Result<Vec<String>, String> {
    if let Some(error) = answer.get("error").and_then(|e| e.as_str()) {
        return Err(crate::i18n::format_message_id("ui.translate_service_said", &[("why", error)]));
    }
    let invalid = || crate::tl_id!("ui.translate_service_odd_answer").to_string();
    match answer.get("translatedText") {
        Some(serde_json::Value::Array(list)) if list.len() == sent => {
            list.iter().map(|text| text.as_str().map(str::to_owned).ok_or_else(invalid)).collect()
        }
        Some(serde_json::Value::String(one)) if sent == 1 => Ok(vec![one.clone()]),
        _ => Err(invalid()),
    }
}

/// Sends the words to the service and waits for their translation. Runs on a thread of its own.
#[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
pub fn request(service: &str, key: &str, target: &str, texts: &[String]) -> Result<Vec<String>, String> {
    let config = ureq::Agent::config_builder()
        .user_agent(format!("NoteCraft/{}", crate::backstage::VERSION))
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(60)))
        .http_status_as_error(false)
        .tls_config(ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let mut body = serde_json::json!({ "q": texts, "source": "auto", "target": target, "format": "text" });
    if !key.trim().is_empty() {
        body["api_key"] = serde_json::Value::String(key.trim().to_string());
    }
    let failed = |e: &dyn std::fmt::Display| crate::i18n::format_message_id("ui.translate_service_unreached", &[("why", &e.to_string())]);
    let mut response = agent.post(&format!("{service}/translate")).send_json(&body).map_err(|e| failed(&e))?;
    let answer: serde_json::Value = response.body_mut().read_json().map_err(|e| failed(&e))?;
    read_answer(&answer, texts.len())
}

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub fn request(_service: &str, _key: &str, _target: &str, _texts: &[String]) -> Result<Vec<String>, String> {
    let _ = Duration::ZERO;
    Err(crate::tl_id!("ui.translate_desktop_required").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(text: &str) -> Vec<Span> {
        vec![Span { text: text.into(), ..Default::default() }]
    }

    #[test]
    fn only_a_service_on_https_or_on_this_computer_is_used() {
        assert_eq!(service(" https://translate.example.org/ "), Some("https://translate.example.org".into()));
        assert_eq!(service("http://localhost:5000"), Some("http://localhost:5000".into()));
        assert_eq!(service("https://127.0.0.1:5000/"), Some("https://127.0.0.1:5000".into()));
        for bad in ["http://translate.example.org", "ftp://example.org", "https://user@example.org", "translate.example.org", "https://", ""] {
            assert_eq!(service(bad), None, "{bad}");
        }
        assert_eq!(host("https://translate.example.org/api"), "translate.example.org");
    }

    #[test]
    fn a_page_sends_its_words_and_takes_their_translation_back() {
        let blocks = vec![
            Block::Heading { level: 1, spans: vec![Span { text: "Hello".into(), bold: true, ..Default::default() }], emoji: Vec::new() },
            Block::Code { lang: "rust".into(), text: "let x = 1;".into(), emoji: Vec::new() },
            Block::Paragraph(
                vec![Span { text: "Good ".into(), ..Default::default() }, Span { text: "morning".into(), italic: true, ..Default::default() }],
                Vec::new(),
            ),
            Block::Paragraph(plain("42"), Vec::new()),
            Block::Table { head: vec![plain("Day"), plain("")], rows: vec![vec![plain("Monday"), plain("3")]], emoji: Vec::new() },
        ];
        let pieces = pieces(&blocks);
        let texts: Vec<&str> = pieces.iter().map(|(_, t)| t.as_str()).collect();
        assert_eq!(texts, ["Hello", "Good morning", "Day", "Monday"], "code, numbers and empty cells are not sent");
        let slots: Vec<Slot> = pieces.iter().map(|(s, _)| *s).collect();
        let back = put_back(&blocks, &slots, &["Hallo".into(), "Guten Morgen".into(), "Tag".into(), "Montag".into()]);
        let Block::Heading { spans, .. } = &back[0] else { panic!() };
        assert_eq!((spans[0].text.as_str(), spans[0].bold), ("Hallo", true), "one look is kept");
        let Block::Paragraph(spans, _) = &back[2] else { panic!() };
        assert_eq!((spans.len(), spans[0].text.as_str(), spans[0].italic), (1, "Guten Morgen", false), "mixed looks become plain");
        assert_eq!(back[1], blocks[1], "code is left alone");
        let Block::Table { head, rows, .. } = &back[4] else { panic!() };
        assert_eq!((words(&head[0]), words(&rows[0][0]), words(&rows[0][1])), ("Tag".into(), "Montag".into(), "3".into()));
    }

    #[test]
    fn page_translation_does_not_send_or_replace_inline_objects() {
        let picture = Span { text: "chart".into(), image: Some("assets/chart.png".into()), ..Default::default() };
        let equation = Span { text: "x^2".into(), math: true, ..Default::default() };
        let blocks = vec![
            Block::Paragraph(vec![Span { text: "See ".into(), ..Default::default() }, picture], vec![]),
            Block::Paragraph(plain("Normal text"), vec![]),
            Block::Table {
                head: vec![vec![Span { text: "Equation: ".into(), ..Default::default() }, equation], plain("Heading")],
                rows: vec![],
                emoji: vec![],
            },
        ];
        let slots: Vec<_> = pieces(&blocks).into_iter().map(|(slot, _)| slot).collect();
        assert_eq!(slots, [Slot { block: 1, cell: None }, Slot { block: 2, cell: Some((0, 1)) }]);
        let all = [Slot { block: 0, cell: None }, slots[0], Slot { block: 2, cell: Some((0, 0)) }, slots[1]];
        let text = ["Ignored".into(), "Bonjour".into(), "Ignored".into(), "Titre".into()];
        let back = put_back(&blocks, &all, &text);
        assert_eq!(back[0], blocks[0]);
        assert_eq!(back[1], Block::Paragraph(plain("Bonjour"), vec![]));
        let Block::Table { head: before, .. } = &blocks[2] else { panic!() };
        let Block::Table { head: after, .. } = &back[2] else { panic!() };
        assert_eq!(after[0], before[0]);
        assert_eq!(after[1], plain("Titre"));
    }

    #[test]
    fn the_answer_has_one_translation_for_each_piece() {
        let answer = serde_json::json!({ "translatedText": ["Hallo", "Welt"] });
        assert_eq!(read_answer(&answer, 2), Ok(vec!["Hallo".into(), "Welt".into()]));
        assert!(read_answer(&answer, 3).is_err());
        assert!(read_answer(&serde_json::json!({ "translatedText": [null] }), 1).is_err());
        assert!(read_answer(&serde_json::json!({ "translatedText": ["Hallo", 123] }), 2).is_err());
        assert_eq!(read_answer(&serde_json::json!({ "translatedText": "Hallo" }), 1), Ok(vec!["Hallo".into()]));
        assert!(read_answer(&serde_json::json!({ "error": "Invalid API key" }), 1).unwrap_err().contains("Invalid API key"));
    }
}
