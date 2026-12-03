//! Linked Notes (issue #522): which paragraphs of a page were written with which source open.
//!
//! OneNote's Linked Notes notes, beside each paragraph written during a session, the web page or
//! document the person was reading. NoteCraft keeps the same in the page's own metadata, as two
//! lines beside the paragraph ids of [`crate::anchors`]: the sources, numbered, and which
//! paragraph id was written with which source.
//!
//! ```text
//! sources: 1|web|https://example.org/a|Example page; 2|file|C:/papers/b.pdf|b.pdf
//! linked: a1b2c3d4=1, 77e0ab12=2
//! ```
//!
//! A source is only ever one the person chose: a web address, a file, another NoteCraft page, or a
//! moment in a recording they made of the page (issue #261).
//! Nothing is recorded unless a session was started, and nothing leaves the page.

/// What kind of thing a source is, which decides how it is opened again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A web address, opened in the browser.
    Web,
    /// A file on this computer, opened in the program the system has for it.
    File,
    /// A NoteCraft page, by its `notecraft:` link.
    Page,
    /// A moment in a recording beside the page (issue #261): `assets/<name>#t=<seconds>`, the
    /// time the paragraph was written while it was being recorded. Played in NoteCraft.
    Recording,
}

impl Kind {
    pub fn id(self) -> &'static str {
        match self {
            Kind::Web => "web",
            Kind::File => "file",
            Kind::Page => "page",
            Kind::Recording => "recording",
        }
    }

    pub fn of(text: &str) -> Option<Kind> {
        match text.trim() {
            "web" => Some(Kind::Web),
            "file" => Some(Kind::File),
            "page" => Some(Kind::Page),
            "recording" => Some(Kind::Recording),
            _ => None,
        }
    }
}

/// One source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub kind: Kind,
    /// The address, path or `notecraft:` link.
    pub target: String,
    /// What it is called, as the person sees it.
    pub title: String,
}

impl Source {
    /// A source for what the person typed or pasted: a web address, a NoteCraft link, or else a
    /// path to a file. `None` for nothing at all.
    pub fn from_text(text: &str) -> Option<Source> {
        let target = text.trim().trim_matches('"').trim();
        if target.is_empty() {
            return None;
        }
        let lower = target.to_ascii_lowercase();
        let kind = if lower.starts_with("https://") || lower.starts_with("http://") {
            Kind::Web
        } else if lower.starts_with("notecraft:") {
            Kind::Page
        } else {
            Kind::File
        };
        let title = match kind {
            Kind::Web => target.split("://").nth(1).unwrap_or(target).trim_end_matches('/').to_string(),
            Kind::File => target.rsplit(['/', '\\']).find(|p| !p.is_empty()).unwrap_or(target).to_string(),
            Kind::Page => target.split(['?', '#']).next().unwrap_or(target).rsplit('/').find(|p| !p.is_empty()).unwrap_or(target).to_string(),
            // Never made from typed text: a recording's moments come from recording it.
            Kind::Recording => target.to_string(),
        };
        Some(Source { kind, target: target.to_string(), title })
    }

    /// The moment `seconds` into the recording `link` (`assets/<name>`), named by the file and
    /// the time.
    pub fn recording(link: &str, seconds: f64) -> Source {
        let seconds = seconds.max(0.0);
        let name = link.rsplit('/').next().unwrap_or(link);
        Source { kind: Kind::Recording, target: format!("{link}#t={seconds:.1}"), title: format!("{name} {}", clock(seconds)) }
    }

    /// The recording a [`Kind::Recording`] source names, and the second in it.
    pub fn recording_moment(&self) -> Option<(&str, f64)> {
        if self.kind != Kind::Recording {
            return None;
        }
        let (link, time) = self.target.rsplit_once("#t=")?;
        Some((link, time.parse::<f64>().ok().filter(|t| t.is_finite() && *t >= 0.0)?))
    }
}

/// A time as minutes and seconds, or hours, minutes and seconds past an hour: `2:05`, `1:02:05`.
pub fn clock(seconds: f64) -> String {
    let whole = seconds.max(0.0) as u64;
    let (h, m, s) = (whole / 3600, whole / 60 % 60, whole % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// How many sources and links one page keeps.
const MAX_SOURCES: usize = 500;
const MAX_LINKS: usize = 2000;

/// The sources of a page and the paragraphs written with each.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Linked {
    sources: Vec<(u32, Source)>,
    links: Vec<(String, u32)>,
}

impl Linked {
    pub fn is_empty(&self) -> bool {
        self.links.is_empty()
    }

    /// The source the paragraph with id `anchor` was written with.
    pub fn source_of(&self, anchor: &str) -> Option<&Source> {
        let n = self.links.iter().find(|(a, _)| a == anchor).map(|(_, n)| *n)?;
        self.sources.iter().find(|(m, _)| *m == n).map(|(_, s)| s)
    }

    /// Every paragraph id with its source, in the order they were linked.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Source)> {
        self.links.iter().filter_map(|(a, n)| self.sources.iter().find(|(m, _)| m == n).map(|(_, s)| (a.as_str(), s)))
    }

    /// Ties the paragraph `anchor` to `source`, in place of any source it had. False when the
    /// page keeps no more.
    pub fn link(&mut self, anchor: &str, source: &Source) -> bool {
        let n = match self.sources.iter().find(|(_, s)| s == source) {
            Some((n, _)) => *n,
            None => {
                if self.sources.len() >= MAX_SOURCES {
                    return false;
                }
                let n = self.sources.iter().map(|(n, _)| *n).max().unwrap_or(0) + 1;
                self.sources.push((n, source.clone()));
                n
            }
        };
        if let Some(link) = self.links.iter_mut().find(|(a, _)| a == anchor) {
            link.1 = n;
        } else if self.links.len() < MAX_LINKS {
            self.links.push((anchor.to_string(), n));
        } else {
            return false;
        }
        self.drop_unused();
        true
    }

    /// Takes the source off the paragraph `anchor`. True when it had one.
    pub fn unlink(&mut self, anchor: &str) -> bool {
        let before = self.links.len();
        self.links.retain(|(a, _)| a != anchor);
        self.drop_unused();
        self.links.len() != before
    }

    /// Keeps only the paragraphs whose ids are still on the page. True when any went.
    pub fn keep_anchors(&mut self, alive: impl Fn(&str) -> bool) -> bool {
        let before = self.links.len();
        self.links.retain(|(a, _)| alive(a));
        self.drop_unused();
        self.links.len() != before
    }

    fn drop_unused(&mut self) {
        let links = &self.links;
        self.sources.retain(|(n, _)| links.iter().any(|(_, m)| m == n));
    }
}

/// Characters a source's fields cannot hold as they are, because the line is split on them.
fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '%' | '#' | '|' | ';' | ',' | '=' | '\n' | '\r' | '"' | '<' | '>' | '&' => {
                let mut buf = [0u8; 4];
                for b in c.encode_utf8(&mut buf).bytes() {
                    out.push_str(&format!("%{b:02X}"));
                }
            }
            c => out.push(c),
        }
    }
    out
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(hex) = text.get(i + 1..i + 3)
            && let Ok(b) = u8::from_str_radix(hex, 16)
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Reads the two lines a page keeps. Anything that does not read is dropped.
pub fn parse(sources: &str, links: &str) -> Linked {
    let mut out = Linked::default();
    for item in sources.split(';') {
        let mut parts = item.trim().splitn(4, '|');
        let (Some(n), Some(kind), Some(target), Some(title)) = (parts.next(), parts.next(), parts.next(), parts.next()) else { continue };
        let (Ok(n), Some(kind)) = (n.trim().parse::<u32>(), Kind::of(kind)) else { continue };
        let target = decode(target);
        if target.is_empty() || out.sources.iter().any(|(m, _)| *m == n) || out.sources.len() >= MAX_SOURCES {
            continue;
        }
        out.sources.push((n, Source { kind, target, title: decode(title) }));
    }
    for item in links.split(',') {
        let Some((anchor, n)) = item.trim().split_once('=') else { continue };
        let Ok(n) = n.trim().parse::<u32>() else { continue };
        let anchor = anchor.trim();
        if crate::anchors::valid_id(anchor)
            && out.sources.iter().any(|(m, _)| *m == n)
            && !out.links.iter().any(|(a, _)| a == anchor)
            && out.links.len() < MAX_LINKS
        {
            out.links.push((anchor.to_string(), n));
        }
    }
    out.drop_unused();
    out
}

/// The two lines a page keeps, sources then links: see [`parse`].
pub fn write(linked: &Linked) -> (String, String) {
    let sources =
        linked.sources.iter().map(|(n, s)| format!("{n}|{}|{}|{}", s.kind.id(), encode(&s.target), encode(&s.title))).collect::<Vec<_>>().join("; ");
    let links = linked.links.iter().map(|(a, n)| format!("{a}={n}")).collect::<Vec<_>>().join(", ");
    (sources, links)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_person_types_is_read_as_a_web_page_a_page_or_a_file() {
        let web = Source::from_text(" https://example.org/a/b/ ").expect("web");
        assert_eq!((web.kind, web.title.as_str()), (Kind::Web, "example.org/a/b"));
        let page = Source::from_text("notecraft:/Work/Plans/Budget?id=12").expect("page");
        assert_eq!((page.kind, page.title.as_str()), (Kind::Page, "Budget"));
        let file = Source::from_text("\"C:\\papers\\report.pdf\"").expect("file");
        assert_eq!((file.kind, file.target.as_str(), file.title.as_str()), (Kind::File, "C:\\papers\\report.pdf", "report.pdf"));
        assert_eq!(Source::from_text("   "), None);
    }

    #[test]
    fn a_moment_in_a_recording_names_its_file_and_time_and_reads_back() {
        let moment = Source::recording("assets/Meeting 2026-12-03.wav", 125.34);
        assert_eq!(moment.kind, Kind::Recording);
        assert_eq!(moment.target, "assets/Meeting 2026-12-03.wav#t=125.3");
        assert_eq!(moment.title, "Meeting 2026-12-03.wav 2:05");
        assert_eq!(moment.recording_moment(), Some(("assets/Meeting 2026-12-03.wav", 125.3)));
        let mut l = Linked::default();
        assert!(l.link("dddd4444", &moment));
        let (sources, links) = write(&l);
        assert_eq!(parse(&sources, &links).source_of("dddd4444"), Some(&moment));
        assert_eq!(clock(3725.0), "1:02:05");
        assert_eq!(Source::from_text("https://a.org").expect("web").recording_moment(), None);
        let broken = Source { kind: Kind::Recording, target: "assets/a.wav#t=soon".into(), title: String::new() };
        assert_eq!(broken.recording_moment(), None);
    }

    #[test]
    fn the_lines_read_back_with_awkward_characters() {
        let mut l = Linked::default();
        let odd = Source { kind: Kind::Web, target: "https://x.org/?a=1&b=2;c|d,e%f#frag|d,e%f".into(), title: "A \"quoted\" <title>\nnext".into() };
        let file = Source { kind: Kind::File, target: "/home/me/ملف.pdf".into(), title: "ملف.pdf".into() };
        assert!(l.link("aaaa1111", &odd));
        assert!(l.link("bbbb2222", &file));
        assert!(l.link("cccc3333", &odd));
        let (sources, links) = write(&l);
        assert!(!sources.contains('\n') && !sources.contains('"'), "{sources}");
        assert_eq!(parse(&sources, &links), l);
        assert_eq!(l.source_of("cccc3333"), Some(&odd));
    }

    #[test]
    fn a_source_no_paragraph_uses_goes() {
        let mut l = Linked::default();
        let a = Source::from_text("https://a.org").expect("a");
        let b = Source::from_text("https://b.org").expect("b");
        l.link("aaaa1111", &a);
        l.link("bbbb2222", &b);
        assert!(l.keep_anchors(|id| id == "aaaa1111"));
        let (sources, _) = write(&l);
        assert!(!sources.contains("b.org"), "{sources}");
        l.link("aaaa1111", &b);
        assert_eq!(l.source_of("aaaa1111"), Some(&b), "relinked");
        assert!(l.unlink("aaaa1111"));
        assert!(l.is_empty());
        assert_eq!(write(&l), (String::new(), String::new()));
    }

    #[test]
    fn junk_is_dropped() {
        let l = parse("x|web|a|b; 1|nope|a|b; 2|web||t; 3|web|https://ok.org|ok", "zz=3, abcd1234=9, abcd1234=3, abcd1234=3");
        assert_eq!(l.iter().count(), 1);
        assert_eq!(l.source_of("abcd1234").map(|s| s.target.as_str()), Some("https://ok.org"));
    }
}
