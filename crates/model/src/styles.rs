//! Editable text styles and presets (issue #1027).
//!
//! Defines the style kinds shown in Home > Styles, per-style formatting
//! properties, built-in presets (`Default`, `OneNote`), and deterministic
//! single-line encoding for `Settings` and `_node.toml`.

/// The text styles available in the Styles gallery and Edit Styles dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StyleKind {
    PageTitle,
    Heading1,
    Heading2,
    Heading3,
    Heading4,
    Heading5,
    Heading6,
    Citation,
    Quote,
    Code,
    Normal,
}

impl StyleKind {
    pub const ALL: [StyleKind; 11] = [
        StyleKind::PageTitle,
        StyleKind::Heading1,
        StyleKind::Heading2,
        StyleKind::Heading3,
        StyleKind::Heading4,
        StyleKind::Heading5,
        StyleKind::Heading6,
        StyleKind::Citation,
        StyleKind::Quote,
        StyleKind::Code,
        StyleKind::Normal,
    ];

    /// The stable identifier matching `ribbon::STYLES` and serialization keys.
    pub fn id(self) -> &'static str {
        match self {
            StyleKind::PageTitle => "title",
            StyleKind::Heading1 => "h1",
            StyleKind::Heading2 => "h2",
            StyleKind::Heading3 => "h3",
            StyleKind::Heading4 => "h4",
            StyleKind::Heading5 => "h5",
            StyleKind::Heading6 => "h6",
            StyleKind::Citation => "citation",
            StyleKind::Quote => "quote",
            StyleKind::Code => "codeblock",
            StyleKind::Normal => "p",
        }
    }

    pub fn parse(id: &str) -> Option<StyleKind> {
        match id.trim() {
            "title" => Some(StyleKind::PageTitle),
            "h1" => Some(StyleKind::Heading1),
            "h2" => Some(StyleKind::Heading2),
            "h3" => Some(StyleKind::Heading3),
            "h4" => Some(StyleKind::Heading4),
            "h5" => Some(StyleKind::Heading5),
            "h6" => Some(StyleKind::Heading6),
            "citation" => Some(StyleKind::Citation),
            "quote" => Some(StyleKind::Quote),
            "codeblock" | "codenumbers" => Some(StyleKind::Code),
            "p" => Some(StyleKind::Normal),
            _ => None,
        }
    }

    pub fn heading(level: u8) -> StyleKind {
        match level {
            1 => StyleKind::Heading1,
            2 => StyleKind::Heading2,
            3 => StyleKind::Heading3,
            4 => StyleKind::Heading4,
            5 => StyleKind::Heading5,
            _ => StyleKind::Heading6,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            StyleKind::PageTitle => "Page Title",
            StyleKind::Heading1 => "Heading 1",
            StyleKind::Heading2 => "Heading 2",
            StyleKind::Heading3 => "Heading 3",
            StyleKind::Heading4 => "Heading 4",
            StyleKind::Heading5 => "Heading 5",
            StyleKind::Heading6 => "Heading 6",
            StyleKind::Citation => "Citation",
            StyleKind::Quote => "Quote",
            StyleKind::Code => "Code",
            StyleKind::Normal => "Normal",
        }
    }
}

/// Minimum and maximum allowed font size (in points/logical pixels at 100% zoom).
pub const MIN_STYLE_SIZE: f32 = 8.0;
pub const MAX_STYLE_SIZE: f32 = 72.0;

/// Formatting properties for a single style.
#[derive(Clone, Debug, PartialEq)]
pub struct StyleDef {
    pub size: f32,
    /// Optional `#rrggbb` color override; `None` uses the active theme token.
    pub color: Option<String>,
    pub bold: bool,
    pub italic: bool,
    /// Optional font family name; `None` uses the theme/default font.
    pub font_family: Option<String>,
}

impl StyleDef {
    pub fn new(size: f32) -> Self {
        Self { size: clamp_size(size), color: None, bold: false, italic: false, font_family: None }
    }

    pub fn with_color(mut self, hex: &str) -> Self {
        self.color = normalize_hex(hex);
        self
    }

    pub fn with_italic(mut self, italic: bool) -> Self {
        self.italic = italic;
        self
    }

    pub fn with_bold(mut self, bold: bool) -> Self {
        self.bold = bold;
        self
    }

    pub fn clamped(mut self) -> Self {
        self.size = clamp_size(self.size);
        self.color = self.color.as_deref().and_then(normalize_hex);
        self.font_family = self.font_family.map(|f| f.trim().to_string()).filter(|f| !f.is_empty());
        self
    }
}

pub fn clamp_size(size: f32) -> f32 {
    if size.is_finite() { size.clamp(MIN_STYLE_SIZE, MAX_STYLE_SIZE) } else { 14.5 }
}

pub fn normalize_hex(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) { Some(format!("#{}", hex.to_ascii_uppercase())) } else { None }
}

/// Complete set of all editable text styles.
#[derive(Clone, Debug, PartialEq)]
pub struct StyleSet {
    pub page_title: StyleDef,
    pub heading1: StyleDef,
    pub heading2: StyleDef,
    pub heading3: StyleDef,
    pub heading4: StyleDef,
    pub heading5: StyleDef,
    pub heading6: StyleDef,
    pub citation: StyleDef,
    pub quote: StyleDef,
    pub code: StyleDef,
    pub normal: StyleDef,
}

impl Default for StyleSet {
    fn default() -> Self {
        Self {
            page_title: StyleDef::new(26.0),
            heading1: StyleDef::new(28.0),
            heading2: StyleDef::new(22.0),
            heading3: StyleDef::new(18.0),
            heading4: StyleDef::new(16.0),
            heading5: StyleDef::new(16.0),
            heading6: StyleDef::new(16.0),
            citation: StyleDef::new(14.5).with_italic(true),
            quote: StyleDef::new(14.5),
            code: StyleDef::new(14.5),
            normal: StyleDef::new(14.5),
        }
    }
}

impl StyleSet {
    /// OneNote-inspired preset with blue accents, varying sizes, and italics on lower headings/quotes.
    pub fn onenote() -> Self {
        Self {
            page_title: StyleDef::new(20.0),
            heading1: StyleDef::new(16.0).with_color("#1E4E79"),
            heading2: StyleDef::new(14.0).with_color("#2E75B5"),
            heading3: StyleDef::new(12.0).with_color("#5B9BD5"),
            heading4: StyleDef::new(12.0).with_color("#5B9BD5").with_italic(true),
            heading5: StyleDef::new(11.0).with_color("#2E75B5").with_italic(true),
            heading6: StyleDef::new(11.0).with_color("#595959").with_italic(true),
            citation: StyleDef::new(11.5).with_color("#595959").with_italic(true),
            quote: StyleDef::new(11.5).with_color("#595959").with_italic(true),
            code: StyleDef::new(11.5),
            normal: StyleDef::new(11.5),
        }
    }

    pub fn get(&self, kind: StyleKind) -> &StyleDef {
        match kind {
            StyleKind::PageTitle => &self.page_title,
            StyleKind::Heading1 => &self.heading1,
            StyleKind::Heading2 => &self.heading2,
            StyleKind::Heading3 => &self.heading3,
            StyleKind::Heading4 => &self.heading4,
            StyleKind::Heading5 => &self.heading5,
            StyleKind::Heading6 => &self.heading6,
            StyleKind::Citation => &self.citation,
            StyleKind::Quote => &self.quote,
            StyleKind::Code => &self.code,
            StyleKind::Normal => &self.normal,
        }
    }

    pub fn get_mut(&mut self, kind: StyleKind) -> &mut StyleDef {
        match kind {
            StyleKind::PageTitle => &mut self.page_title,
            StyleKind::Heading1 => &mut self.heading1,
            StyleKind::Heading2 => &mut self.heading2,
            StyleKind::Heading3 => &mut self.heading3,
            StyleKind::Heading4 => &mut self.heading4,
            StyleKind::Heading5 => &mut self.heading5,
            StyleKind::Heading6 => &mut self.heading6,
            StyleKind::Citation => &mut self.citation,
            StyleKind::Quote => &mut self.quote,
            StyleKind::Code => &mut self.code,
            StyleKind::Normal => &mut self.normal,
        }
    }

    /// Encodes this style set as a single line (`kind:size:color:bold:italic:family` joined by `,`).
    pub fn encode(&self) -> String {
        StyleKind::ALL
            .iter()
            .map(|&kind| {
                let d = self.get(kind).clone().clamped();
                let color = d.color.as_deref().unwrap_or("");
                let family = d.font_family.as_deref().map(esc_field).unwrap_or_default();
                format!("{}:{:.2}:{}:{}:{}:{}", kind.id(), d.size, color, u8::from(d.bold), u8::from(d.italic), family)
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Decodes a [`StyleSet::encode`] string, falling back to `Default` for missing or invalid entries.
    pub fn decode(text: &str) -> Self {
        let mut set = Self::default();
        for entry in text.split(',') {
            let mut parts = entry.split(':');
            let Some(kind) = parts.next().and_then(StyleKind::parse) else { continue };
            let Some(size) = parts.next().and_then(|s| s.parse::<f32>().ok()) else { continue };
            let color = parts.next().and_then(normalize_hex);
            let bold = parts.next().is_some_and(|v| v == "1" || v == "true");
            let italic = parts.next().is_some_and(|v| v == "1" || v == "true");
            let font_family = parts.next().map(unesc_field).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            *set.get_mut(kind) = StyleDef { size: clamp_size(size), color, bold, italic, font_family };
        }
        set
    }
}

/// A named collection of styles.
#[derive(Clone, Debug, PartialEq)]
pub struct StylePreset {
    pub id: String,
    pub name: String,
    pub builtin: bool,
    pub styles: StyleSet,
}

impl StylePreset {
    pub const DEFAULT_ID: &'static str = "default";
    pub const ONENOTE_ID: &'static str = "onenote";

    pub fn builtins() -> Vec<StylePreset> {
        vec![
            StylePreset { id: Self::DEFAULT_ID.into(), name: "Default".into(), builtin: true, styles: StyleSet::default() },
            StylePreset { id: Self::ONENOTE_ID.into(), name: "OneNote".into(), builtin: true, styles: StyleSet::onenote() },
        ]
    }

    pub fn valid_user_id(id: &str) -> bool {
        !id.is_empty()
            && id != Self::DEFAULT_ID
            && id != Self::ONENOTE_ID
            && id != "custom"
            && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
    }

    pub fn next_user_id(name: &str, existing: &[StylePreset]) -> String {
        let slug: String = name.trim().to_ascii_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
        let slug = slug.trim_matches('_');
        let base = if slug.is_empty() { "user_preset".to_string() } else { slug.to_string() };
        let free = |candidate: &str| Self::valid_user_id(candidate) && !existing.iter().any(|p| p.id == candidate);
        if free(&base) {
            return base;
        }
        (1..).map(|n| format!("{base}_{n}")).find(|c| free(c)).unwrap_or_else(|| "user_preset".into())
    }

    /// Finds the ID of the first built-in or user preset whose styles match `styles`.
    pub fn matching_id(styles: &StyleSet, presets: &[StylePreset]) -> Option<String> {
        let builtins = Self::builtins();
        builtins.iter().chain(presets.iter()).find(|p| &p.styles == styles).map(|p| p.id.clone())
    }

    pub fn encode_list(list: &[StylePreset]) -> String {
        list.iter()
            .filter(|p| !p.builtin && Self::valid_user_id(&p.id))
            .map(|p| format!("{}|{}|{}", esc_preset(&p.id), esc_preset(&p.name), esc_preset(&p.styles.encode())))
            .collect::<Vec<_>>()
            .join(";")
    }

    pub fn decode_list(text: &str) -> Vec<StylePreset> {
        text.split(';')
            .filter_map(|entry| {
                let mut parts = entry.split('|');
                let id = unesc_preset(parts.next()?.trim());
                let name = unesc_preset(parts.next()?);
                let encoded = unesc_preset(parts.next()?);
                Self::valid_user_id(&id).then(|| StylePreset {
                    name: if name.trim().is_empty() { id.clone() } else { name },
                    id,
                    builtin: false,
                    styles: StyleSet::decode(&encoded),
                })
            })
            .collect()
    }
}

fn esc_field(text: &str) -> String {
    text.replace('%', "%25").replace(':', "%3A").replace(',', "%2C").replace('|', "%7C").replace(';', "%3B").replace('\n', "%0A").replace('\r', "%0D")
}

fn unesc_field(text: &str) -> String {
    text.replace("%0D", "\r").replace("%0A", "\n").replace("%3B", ";").replace("%7C", "|").replace("%2C", ",").replace("%3A", ":").replace("%25", "%")
}

fn esc_preset(text: &str) -> String {
    text.replace('%', "%25").replace('|', "%7C").replace(';', "%3B").replace('\n', "%0A").replace('\r', "%0D")
}

fn unesc_preset(text: &str) -> String {
    text.replace("%0D", "\r").replace("%0A", "\n").replace("%3B", ";").replace("%7C", "|").replace("%25", "%")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_set_round_trips_through_encode_decode() {
        let mut set = StyleSet::onenote();
        set.heading1.font_family = Some("Noto Sans, Serif:1".into());
        set.normal.bold = true;
        set.page_title.size = 32.5;

        let encoded = set.encode();
        let decoded = StyleSet::decode(&encoded);
        assert_eq!(decoded, set);
    }

    #[test]
    fn preset_list_round_trips_and_skips_invalid_ids() {
        let mut custom = StyleSet::onenote();
        custom.heading2.size = 19.0;
        let presets = vec![
            StylePreset { id: "user_preset_1".into(), name: "My | Preset; 100%".into(), builtin: false, styles: custom.clone() },
            StylePreset { id: "default".into(), name: "Cannot Override".into(), builtin: false, styles: StyleSet::default() },
        ];
        let encoded = StylePreset::encode_list(&presets);
        let decoded = StylePreset::decode_list(&encoded);
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0].id, "user_preset_1");
        assert_eq!(decoded[0].name, "My | Preset; 100%");
        assert_eq!(decoded[0].styles, custom);
    }

    #[test]
    fn next_user_id_avoids_reserved_and_taken_names() {
        let existing = vec![StylePreset { id: "work".into(), name: "Work".into(), builtin: false, styles: StyleSet::default() }];
        assert_eq!(StylePreset::next_user_id("Default", &existing), "default_1");
        assert_eq!(StylePreset::next_user_id("Work", &existing), "work_1");
        assert_eq!(StylePreset::next_user_id("Research Notes", &existing), "research_notes");
    }
}
