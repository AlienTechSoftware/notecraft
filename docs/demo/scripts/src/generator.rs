#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
//! Builds full HTML and CMGFM Welcome notebooks under `docs/demo/DemoNotebook` from `docs/demo/scripts/content`.
//!
//! The two notebooks contain the same tour in sixteen languages. Every page and asset is
//! converted to the notebook's one format. Both generated formats are bundled by installers and
//! refreshed into the app-managed Welcome notebook at startup.
//!
//! The output is deterministic: the same content gives the same bytes, so `cargo xtask
//! demo-check` can fail when the checked-in notebook is older than its content.
//!
//! ```text
//! cargo xtask demo          # build docs/demo/DemoNotebook/html and /cmgfm
//! cargo xtask demo html     # build only docs/demo/DemoNotebook/html
//! cargo xtask demo cmgfm    # build only docs/demo/DemoNotebook/cmgfm
//! cargo xtask demo both     # explicitly build both formats
//! cargo xtask demo-check    # build to a scratch folder and compare, without writing
//! ```

use notecraft_model::{kv, names};
use notecraft_store::check;
use notecraft_store::links::{self, Link};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const NOTEBOOK_TITLE: &str = "Welcome to NoteCraft";
const VERSION_MARK: &str = "{{version}}";
/// Every node carries this date, so a rebuild changes nothing but what the content changed.
const DATE: &str = "2026-10-18T00:00:00Z";
const START_FOLDER: &str = "00-start";
const START_TITLE: &str = "Start here";
const HOW_TO_FOLDER: &str = "how-to";
/// The optional OCR section of a language group: its content is `content/<language>/ocr/`.
const OCR_FOLDER: &str = "ocr";
const OCR_TITLE: &str = "OCR";
const OCR_ORDER: u32 = 20;
/// Put into the start page where the list of languages goes.
const LANGUAGES_MARK: &str = "{{languages}}";

/// One language of the tour.
struct Language {
    /// ISO 639-1 code, also the content folder and part of the group's folder name.
    code: &'static str,
    /// The language's own name for itself, shown as the group's title and as the link.
    name: &'static str,
    /// Its English name, shown beside the link for a reader who cannot read the script.
    english: &'static str,
    /// The title of the How to section in that language.
    how_to: &'static str,
    rtl: bool,
    /// The group's folder number: `10-en`, `20-ar`. Also decides its order in the tree.
    number: u32,
    color: &'static str,
}

/// The eighteen languages of the demo, left-to-right ones first. The How to titles are
/// the plain word for a short guide in each language; a native reader may improve them.
const LANGUAGES: &[Language] = &[
    Language { code: "en", name: "English", english: "English", how_to: "How to", rtl: false, number: 10, color: "purple" },
    Language { code: "es", name: "Español", english: "Spanish", how_to: "Cómo hacer", rtl: false, number: 11, color: "blue" },
    Language { code: "fr", name: "Français", english: "French", how_to: "Comment faire", rtl: false, number: 12, color: "teal" },
    Language { code: "de", name: "Deutsch", english: "German", how_to: "Anleitung", rtl: false, number: 13, color: "green" },
    Language {
        code: "hi", name: "हिन्दी", english: "Hindi", how_to: "कैसे करें", rtl: false, number: 14, color: "yellow"
    },
    Language { code: "ru", name: "Русский", english: "Russian", how_to: "Как сделать", rtl: false, number: 15, color: "orange" },
    Language { code: "zh", name: "中文（简体）", english: "Chinese, Simplified", how_to: "使用指南", rtl: false, number: 16, color: "red" },
    Language { code: "ja", name: "日本語", english: "Japanese", how_to: "使い方", rtl: false, number: 17, color: "magenta" },
    Language { code: "ko", name: "한국어", english: "Korean", how_to: "사용 방법", rtl: false, number: 18, color: "gray" },
    Language { code: "tr", name: "Türkçe", english: "Turkish", how_to: "Nasıl yapılır", rtl: false, number: 19, color: "orange" },
    Language { code: "ar", name: "العربية", english: "Arabic", how_to: "كيف", rtl: true, number: 20, color: "purple" },
    Language { code: "fa", name: "فارسی", english: "Persian", how_to: "راهنما", rtl: true, number: 21, color: "blue" },
    Language { code: "ur", name: "اردو", english: "Urdu", how_to: "طریقہ", rtl: true, number: 22, color: "teal" },
    Language { code: "he", name: "עברית", english: "Hebrew", how_to: "איך", rtl: true, number: 23, color: "green" },
    Language { code: "pl", name: "Polski", english: "Polish", how_to: "Poradniki", rtl: false, number: 24, color: "red" },
    Language { code: "pt", name: "Português (Brasil)", english: "Portuguese", how_to: "Como fazer", rtl: false, number: 25, color: "blue" },
    Language { code: "uk", name: "Українська", english: "Ukrainian", how_to: "Як зробити", rtl: false, number: 26, color: "blue" },
    Language { code: "hu", name: "Magyar", english: "Hungarian", how_to: "Útmutatók", rtl: false, number: 27, color: "green" },
];

impl Language {
    fn folder(&self) -> String {
        format!("{}-{}", self.number, self.code)
    }
}

/// One page as read from the content folder.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Source {
    /// From the file name: `20-write-a-page.md` is order 20, folder `write-a-page`.
    order: u32,
    slug: String,
    title: String,
    html: bool,
    /// `rtl` or `ltr` when the front matter says; otherwise the language decides.
    dir: Option<String>,
    /// The paragraphs this page justifies, by their position among its blocks, as the
    /// page's head records them (`notecraft_model::justify`). Checked against the body when
    /// the file is read, so a page edited without moving the number fails the build rather
    /// than quietly justifying the wrong paragraph.
    justify: Option<String>,
    body: String,
    /// A calendar page (owner, 2026-12-29): the card and its options, from front matter
    /// `calendar:`, `year:`, `month:` and the optional `style:`, `week_start:` and `first_month:`.
    /// The body is its introduction; the calendar is written after it in the page's language.
    calendar: Option<(String, notecraft_store::page_templates::CalendarOptions)>,
    /// The page's table layout line (`notecraft_model::tablecols`), as a calendar sets it.
    columns: Option<String>,
}

/// What a build made, for the report and the tests.
#[derive(Debug, Default)]
struct Built {
    languages: Vec<String>,
    pages: usize,
}

pub(crate) fn run() -> ExitCode {
    let task = std::env::args().nth(1).unwrap_or_else(|| "build".to_string());
    let selection = std::env::args().nth(2).unwrap_or_else(|| "both".to_string());
    let here = std::env::var("CARGO_MANIFEST_DIR").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."));
    let content = here.join("content");
    // The pictures a demo page shows live with the repository's other art, attributed
    // there: `docs/demo/scripts` is three levels down from the root.
    let art = here.parent().and_then(|p| p.parent()).and_then(|p| p.parent()).map(|r| r.join("assets").join("demo")).unwrap_or_default();
    let out = here.parent().map(|p| p.join("DemoNotebook")).unwrap_or_else(|| PathBuf::from("DemoNotebook"));
    let result = match task.as_str() {
        "build" => workspace_version(&here).and_then(|v| {
            let formats = selected_formats(&selection)?;
            build_in_place(&content, &out, &art, &v, &formats)
        }),
        "check" => workspace_version(&here).and_then(|v| check_in_place(&content, &out, &art, &v)),
        other => Err(format!("unknown task '{other}'. Tasks: build check")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DemoFormat {
    Html,
    Cmgfm,
}

fn selected_formats(selection: &str) -> Result<Vec<DemoFormat>, String> {
    match selection {
        "html" => Ok(vec![DemoFormat::Html]),
        "cmgfm" => Ok(vec![DemoFormat::Cmgfm]),
        "both" => Ok(vec![DemoFormat::Html, DemoFormat::Cmgfm]),
        other => Err(format!("unknown format '{other}'. Choose html, cmgfm, or both")),
    }
}

fn workspace_version(here: &Path) -> Result<String, String> {
    let root = here.parent().and_then(Path::parent).and_then(Path::parent).ok_or_else(|| "cannot find repository root".to_string())?;
    let manifest = fs::read_to_string(root.join("Cargo.toml")).map_err(|e| format!("read workspace manifest: {e}"))?;
    let mut in_section = false;
    for line in manifest.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_section = trimmed == "[workspace.package]";
        } else if in_section
            && let Some(rest) = trimmed.strip_prefix("version")
            && let Some(value) = rest.trim_start().strip_prefix('=')
        {
            let version = value.trim().trim_matches('"');
            if !version.is_empty() {
                return Ok(version.to_string());
            }
        }
    }
    Err("workspace package version is missing".into())
}

/// Builds into `out`, replacing what is there. Only a folder that holds this notebook (or
/// nothing) is replaced, so a wrong path cannot delete someone's notes.
fn build_in_place(content: &Path, out: &Path, art: &Path, version: &str, formats: &[DemoFormat]) -> Result<(), String> {
    if out.exists() {
        let old_node = notecraft_store::tree::read_node(out);
        let old_layout = old_node.as_ref().is_some_and(|n| n.title == NOTEBOOK_TITLE);
        let html_node = notecraft_store::tree::read_node(&out.join("html"));
        let cmgfm_node = notecraft_store::tree::read_node(&out.join("cmgfm"));
        let paired_layout = html_node.as_ref().is_some_and(|node| node.title == NOTEBOOK_TITLE)
            && cmgfm_node.as_ref().is_some_and(|node| node.title == NOTEBOOK_TITLE);
        let partial_layout = html_node.as_ref().is_some_and(|node| node.title == NOTEBOOK_TITLE)
            || cmgfm_node.as_ref().is_some_and(|node| node.title == NOTEBOOK_TITLE);
        let selected_layout = formats.iter().any(|format| {
            let path = out.join(format.folder());
            notecraft_store::tree::read_node(&path).is_some_and(|node| node.title == NOTEBOOK_TITLE)
        });
        let ours = old_layout || paired_layout || partial_layout || selected_layout;
        let empty = fs::read_dir(out).map(|mut rd| rd.next().is_none()).unwrap_or(false);
        if !ours && !empty {
            return Err(format!("{} exists and is not the Welcome notebook; not touching it", out.display()));
        }
        fs::remove_dir_all(out).map_err(|e| format!("cannot clear {}: {e}", out.display()))?;
    }
    let built = build(content, out, art, version, formats)?;
    for format in formats {
        verify(&out.join(format.folder()))?;
    }
    if formats.len() == 2 {
        verify_pair(out)?;
    }
    println!(
        "demo: built {} format(s) with {} languages ({}) and {} pages per format",
        out.display(),
        built.languages.len(),
        built.languages.join(", "),
        built.pages
    );
    Ok(())
}

/// Builds into a scratch folder and compares it with `out`, file by file.
fn check_in_place(content: &Path, out: &Path, art: &Path, version: &str) -> Result<(), String> {
    let scratch = std::env::temp_dir().join(format!("notecraft-demo-check-{}", std::process::id()));
    let _ = fs::remove_dir_all(&scratch);
    let fresh = scratch.join("DemoNotebook");
    let both = selected_formats("both")?;
    let result = build(content, &fresh, art, version, &both).and_then(|_| verify_pair(&fresh)).and_then(|()| {
        let want = snapshot(&fresh)?;
        let have = snapshot(out)?;
        let mut differences: Vec<String> = Vec::new();
        for (path, bytes) in &want {
            match have.get(path) {
                None => differences.push(format!("missing: {path}")),
                Some(b) if b != bytes => differences.push(format!("differs: {path}")),
                Some(_) => {}
            }
        }
        for path in have.keys() {
            if !want.contains_key(path) {
                differences.push(format!("extra: {path}"));
            }
        }
        if differences.is_empty() {
            println!("demo-check: {} files, {} up to date with its content", want.len(), out.display());
            Ok(())
        } else {
            Err(format!("{} is out of date; run `cargo xtask demo`:\n  {}", out.display(), differences.join("\n  ")))
        }
    });
    let _ = fs::remove_dir_all(&scratch);
    result
}

/// Writes the notebook under `out`, which must not exist yet.
fn build(content: &Path, out: &Path, art: &Path, version: &str, formats: &[DemoFormat]) -> Result<Built, String> {
    fs::create_dir_all(out).map_err(|e| format!("cannot create {}: {e}", out.display()))?;
    let mut full = Built::default();
    for format in formats {
        let variant = build_variant(content, &out.join(format.folder()), art, format.page_format(), version)?;
        if full.languages.is_empty() {
            full.languages = variant.languages.clone();
        }
        full.pages = variant.pages;
    }
    Ok(full)
}

impl DemoFormat {
    fn folder(self) -> &'static str {
        match self {
            Self::Html => "html",
            Self::Cmgfm => "cmgfm",
        }
    }

    fn page_format(self) -> notecraft_model::PageFormat {
        match self {
            Self::Html => notecraft_model::PageFormat::Html,
            Self::Cmgfm => notecraft_model::PageFormat::Cmgfm,
        }
    }
}

fn build_variant(content: &Path, out: &Path, art: &Path, target_format: notecraft_model::PageFormat, version: &str) -> Result<Built, String> {
    let mut built = Built::default();
    fs::create_dir_all(out).map_err(|e| format!("cannot create {}: {e}", out.display()))?;
    let format_name = match target_format {
        notecraft_model::PageFormat::Html => "html",
        notecraft_model::PageFormat::Cmgfm => "cmgfm",
    };
    write(&out.join("_node.toml"), &node_toml("notebook", NOTEBOOK_TITLE, &id_for("notebook"), 10, Some(format_name), Some("purple")))?;

    // The languages with content, in table order.
    let present: Vec<&Language> = LANGUAGES.iter().filter(|l| content.join(l.code).is_dir()).collect();
    if present.is_empty() {
        return Err(format!("no language folder under {}", content.display()));
    }

    // Start here: one page, with the list of languages where the mark is.
    let start = out.join(START_FOLDER);
    fs::create_dir_all(&start).map_err(|e| format!("cannot create {}: {e}", start.display()))?;
    write(&start.join("_node.toml"), &node_toml("section", START_TITLE, &id_for(START_FOLDER), 10, None, None))?;
    let start_page = read_source(&content.join("start").join("welcome.html"), 10)?;
    let start_page =
        Source { title: start_page.title.replace(VERSION_MARK, version), body: start_page.body.replace(VERSION_MARK, version), ..start_page };
    let list = language_list(&present);
    let body = start_page.body.replace(LANGUAGES_MARK, &list);
    let start_page = convert_source(Source { body, ..start_page }, target_format, &content.join("start").join("welcome.html"))?;
    write_page(&start.join("welcome"), &start_page, &id_for("start/welcome"), None, art)?;
    built.pages += 1;

    for (n, lang) in present.iter().enumerate() {
        let group = out.join(lang.folder());
        fs::create_dir_all(&group).map_err(|e| format!("cannot create {}: {e}", group.display()))?;
        let order = 20 + 10 * n as u32;
        write(&group.join("_node.toml"), &node_toml("section-group", lang.name, &id_for(&lang.folder()), order, None, Some(lang.color)))?;
        let section = group.join(HOW_TO_FOLDER);
        fs::create_dir_all(&section).map_err(|e| format!("cannot create {}: {e}", section.display()))?;
        write(&section.join("_node.toml"), &node_toml("section", lang.how_to, &id_for(&format!("{}/how-to", lang.folder())), 10, None, None))?;
        let sources = read_sources(&content.join(lang.code))?;
        if sources.is_empty() {
            return Err(format!("{}: no pages", content.join(lang.code).display()));
        }
        let default_dir = if lang.rtl { Some("rtl") } else { None };
        for s in &sources {
            let id = id_for(&format!("{}/how-to/{}", lang.folder(), s.slug));
            let page = section.join(&s.slug);
            // A page with ink names it, as every page with ink must: the folder and the
            // page's own words have to agree. See docs/dom_serialization/page-model.md section 5.
            let inked = matches!(s.slug.as_str(), "pictures-and-files" | "shapes" | "handwriting-and-drawing");
            let s = if inked {
                Source {
                    body: format!(
                        "{}

![Ink](ink.svg)
",
                        s.body.trim_end()
                    ),
                    ..s.clone()
                }
            } else {
                s.clone()
            };
            let source_path = content.join(lang.code).join(format!("{}-{}.{}", s.order, s.slug, if s.html { "html" } else { "md" }));
            let s = with_calendar(s, &calendar_names(content, lang.code)?, &source_path)?;
            let s = convert_source(s, target_format, &source_path)?;
            write_page(&page, &s, &id, default_dir, art)?;
            // Keep the pictures-and-files sample, and add dedicated shape and handwriting
            // pages to show that ink can be drawn and edited on a page.
            if s.slug == "pictures-and-files" {
                write_ink(&page)?;
            } else if s.slug == "shapes" {
                write_shapes_ink(&page)?;
            } else if s.slug == "handwriting-and-drawing" {
                write_handwriting_ink(&page)?;
            }
            built.pages += 1;
        }
        if let Some(pages) = ocr_pages(&content.join(lang.code))? {
            // OCR is one section. Each top page is a file NN-slug.md in it; the pages nested under
            // it are the files of the folder NN-slug/ beside that file.
            let ocr = group.join(OCR_FOLDER);
            fs::create_dir_all(&ocr).map_err(|e| format!("cannot create {}: {e}", ocr.display()))?;
            write(
                &ocr.join("_node.toml"),
                &node_toml("section", OCR_TITLE, &id_for(&format!("{}/{OCR_FOLDER}", lang.folder())), OCR_ORDER, None, None),
            )?;
            let default_dir = if lang.rtl { Some("rtl") } else { None };
            for (top, subs) in &pages {
                let page_dir = ocr.join(&top.slug);
                let top_id = id_for(&format!("{}/{OCR_FOLDER}/{}", lang.folder(), top.slug));
                let top_path =
                    content.join(lang.code).join(OCR_FOLDER).join(format!("{}-{}.{}", top.order, top.slug, if top.html { "html" } else { "md" }));
                let top_source = convert_source(top.clone(), target_format, &top_path)?;
                write_page(&page_dir, &top_source, &top_id, default_dir, art)?;
                built.pages += 1;
                for s in subs {
                    let id = id_for(&format!("{}/{OCR_FOLDER}/{}/{}", lang.folder(), top.slug, s.slug));
                    let sub_path = content.join(lang.code).join(OCR_FOLDER).join(format!("{}-{}", top.order, top.slug)).join(format!(
                        "{}-{}.{}",
                        s.order,
                        s.slug,
                        if s.html { "html" } else { "md" }
                    ));
                    let sub_source = convert_source(s.clone(), target_format, &sub_path)?;
                    write_page(&page_dir.join(&sub_source.slug), &sub_source, &id, default_dir, art)?;
                    built.pages += 1;
                }
            }
        }
        built.languages.push(lang.code.to_string());
    }
    Ok(built)
}

/// The top pages of a language's OCR section, each with the pages nested under it. A top page is a
/// file `NN-slug.md` in the OCR folder; its nested pages are the files of the folder `NN-slug/`.
/// A language without the folder has no OCR section, and that is not an error.
fn ocr_pages(language: &Path) -> Result<Option<Vec<(Source, Vec<Source>)>>, String> {
    let dir = language.join(OCR_FOLDER);
    if !dir.is_dir() {
        return Ok(None);
    }
    let tops = read_sources(&dir)?;
    if tops.is_empty() {
        return Err(format!("{}: no pages", dir.display()));
    }
    let mut out = Vec::new();
    for top in tops {
        let nested_dir = dir.join(format!("{}-{}", top.order, top.slug));
        let subs = if nested_dir.is_dir() { read_sources(&nested_dir)? } else { Vec::new() };
        out.push((top, subs));
    }
    Ok(Some(out))
}

/// The bullet list on the start page: each language's own name as the link, its English
/// name after it, and a note on the ones that read right to left.
fn language_list(present: &[&Language]) -> String {
    let mut out = String::new();
    for l in present {
        let note = if l.rtl { ", right to left" } else { "" };
        // The English name only when it adds something: "English, English" would not.
        let english = if l.english == l.name { String::new() } else { format!(", {}", l.english) };
        out.push_str(&format!("<li><a href=\"../../{}/\">{}</a>{english}{note}</li>\n", l.folder(), l.name));
    }
    out.trim_end().to_string()
}

/// Writes one page folder: `index.md` or `index.html` with the page's metadata, and
/// every picture the page names, copied in from the repository's own `assets/demo`.
fn write_page(dir: &Path, s: &Source, id: &str, default_dir: Option<&str>, art: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let dir_value = s.dir.as_deref().or(default_dir);
    // A page carries its title in its head, and the window draws it above the words. A
    // body that opens with that same title as a heading would show it twice, so the
    // heading comes off here and the content files keep it for reading on their own.
    let s = &Source { body: without_title_heading(&s.body, &s.title), ..s.clone() };
    copy_assets(dir, &s.body, art)?;
    let look = look_of(&s.slug);
    if s.html {
        let page = html_page(&s.title, id, s.order, dir_value, &s.body, look, s.justify.as_deref());
        write(&dir.join("index.html"), &with_columns_meta(&page, s.columns.as_deref()))
    } else {
        let page = markdown_page(&s.title, id, s.order, dir_value, &s.body, look, s.justify.as_deref());
        write(&dir.join("index.md"), &with_columns_front(&page, s.columns.as_deref()))
    }
}

/// The options a calendar page's front matter gives: the month and year it shows, and optionally
/// its colours, the day weeks start on and where a fiscal year starts. It marks no day as today,
/// so the notebook is the same whenever it is built.
fn calendar_options(path: &Path, front: &str, id: &str) -> Result<notecraft_store::page_templates::CalendarOptions, String> {
    use notecraft_store::page_templates::{CalendarOptions, CalendarSize, CalendarStyle, calendar_card};
    if calendar_card(id).is_none() {
        return Err(format!("{}: '{id}' is not a calendar", path.display()));
    }
    let number = |key: &str| -> Result<Option<i64>, String> {
        front_value(front, key)
            .map(|v| v.trim().parse::<i64>().map_err(|_| format!("{}: {key} must be a number, not '{v}'", path.display())))
            .transpose()
    };
    let year = number("year")?.ok_or_else(|| format!("{}: a calendar needs a year", path.display()))?;
    let month =
        number("month")?.filter(|m| (1..=12).contains(m)).ok_or_else(|| format!("{}: a calendar needs a month from 1 to 12", path.display()))?;
    let style = match front_value(front, "style") {
        Some(v) => CalendarStyle::parse(&v).ok_or_else(|| format!("{}: '{v}' is not a calendar style", path.display()))?,
        None => CalendarStyle::default(),
    };
    let week_start = number("week_start")?.unwrap_or(0).clamp(0, 6) as u32;
    let first_month = number("first_month")?.map(|m| m.clamp(1, 12) as u32);
    let size = match front_value(front, "size") {
        Some(v) => CalendarSize::parse(&v).ok_or_else(|| format!("{}: '{v}' is not a calendar size", path.display()))?,
        None => CalendarSize::default(),
    };
    Ok(CalendarOptions { year, month: month as u32, week_start, style, layout: None, first_month, today: None, size })
}

/// The words a calendar is written in for the content folder `code`, from the interface's own
/// catalog (`i18n/`), so the notebook and the window name months and days alike. English keeps
/// the calendar's own English.
fn calendar_names(content: &Path, code: &str) -> Result<notecraft_store::page_templates::CalendarNames, String> {
    let names = notecraft_store::page_templates::CalendarNames::default();
    if code == "en" {
        return Ok(names);
    }
    let file = if code == "pt" { "pt-BR".to_string() } else { code.to_string() };
    let root = content.ancestors().nth(4).ok_or_else(|| format!("{}: no repository above it", content.display()))?;
    let path = root.join("i18n").join(format!("{file}.tsv"));
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let catalog: std::collections::HashMap<&str, &str> = text
        .lines()
        .filter_map(|l| l.strip_prefix("@id\t"))
        .filter_map(|rest| rest.split_once('\t'))
        .map(|(k, v)| (k, v.trim_end_matches('\r')))
        .collect();
    let word = |key: String| -> Result<String, String> {
        catalog.get(key.as_str()).map(|v| (*v).to_string()).ok_or_else(|| format!("{}: no {key}", path.display()))
    };
    let months: Vec<String> = (1..=12).map(|m| word(format!("ui.month_{m}"))).collect::<Result<_, _>>()?;
    let days: Vec<String> = (0..7).map(|d| word(format!("ui.weekday_short_{d}"))).collect::<Result<_, _>>()?;
    let days: [String; 7] = days.try_into().map_err(|_| "seven days".to_string())?;
    Ok(notecraft_store::page_templates::CalendarNames {
        months: months.try_into().map_err(|_| "twelve months".to_string())?,
        weekdays: days.clone(),
        short_weekdays: days,
        notes: word("ui.calendar_notes".to_string())?,
        notes_hint: word("ui.calendar_notes_hint".to_string())?,
        fiscal_year: word("ui.calendar_fiscal_year".to_string())?,
        quarter: word("ui.calendar_quarter".to_string())?,
    })
}

/// A calendar page with its calendar written after its introduction, in `names`, with the boxes,
/// column widths and colours the calendar has. Any other page is as it was.
fn with_calendar(source: Source, names: &notecraft_store::page_templates::CalendarNames, path: &Path) -> Result<Source, String> {
    let Some((id, options)) = source.calendar.clone() else { return Ok(source) };
    if source.html {
        return Err(format!("{}: a calendar page is written in Markdown", path.display()));
    }
    let intro = without_title_heading(&source.body, &source.title);
    let calendar =
        notecraft_store::page_templates::calendar_body_in(&id, &options, names).ok_or_else(|| format!("{}: no calendar {id}", path.display()))?;
    let before = notecraft_formats::boxes::read(notecraft_model::PageFormat::Cmgfm, &intro).0.len();
    let (widths, boxes) =
        notecraft_store::page_templates::calendar_layout(&id, &options, before).ok_or_else(|| format!("{}: no calendar {id}", path.display()))?;
    let words = format!("{}\n\n{calendar}", intro.trim_end());
    let blocks = notecraft_formats::boxes::read(notecraft_model::PageFormat::Cmgfm, &words).0;
    let body = notecraft_formats::boxes::write(notecraft_model::PageFormat::Cmgfm, &blocks, boxes.as_deref());
    Ok(Source { body, columns: Some(notecraft_model::tablecols::write(&widths)), ..source })
}

/// A Markdown page with its table layout line in its front matter, as the store keeps it.
fn with_columns_front(page: &str, columns: Option<&str>) -> String {
    match columns {
        Some(line) => page.replacen("tags: []\n---", &format!("columns: {line}\ntags: []\n---"), 1),
        None => page.to_string(),
    }
}

/// An HTML page with its table layout line in its head, as the store keeps it.
fn with_columns_meta(page: &str, columns: Option<&str>) -> String {
    match columns {
        Some(line) => page.replacen("</head>", &format!("<meta name=\"notecraft:columns\" content=\"{}\">\n</head>", escape(line)), 1),
        None => page.to_string(),
    }
}

/// Converts a source page into the selected notebook format without changing its blocks or layout.
fn convert_source(mut source: Source, target: notecraft_model::PageFormat, path: &Path) -> Result<Source, String> {
    let input = if source.html { notecraft_model::PageFormat::Html } else { notecraft_model::PageFormat::Cmgfm };
    if input == target {
        return Ok(source);
    }
    let (blocks, containers) = notecraft_formats::boxes::read(input, &source.body);
    let body = notecraft_formats::boxes::write(target, &blocks, containers.as_deref());
    let (converted_blocks, converted_containers) = notecraft_formats::boxes::read(target, &body);
    if blocks != converted_blocks || containers != converted_containers {
        let difference = blocks
            .iter()
            .zip(&converted_blocks)
            .enumerate()
            .find(|(_, (left, right))| left != right)
            .map(|(index, (left, right))| format!("block {index}: {left:?} -> {right:?}"))
            .unwrap_or_else(|| format!("{} blocks -> {} blocks", blocks.len(), converted_blocks.len()));
        return Err(format!(
            "{}: converting to {target:?} changed page content or layout ({difference}; layout {containers:?} -> {converted_containers:?})",
            path.display()
        ));
    }
    if let Some(justify) = &source.justify {
        check_justify(path, justify, target == notecraft_model::PageFormat::Html, &body)?;
    }
    source.body = body;
    source.html = target == notecraft_model::PageFormat::Html;
    Ok(source)
}

/// A body without the heading that only repeats the page's title.
fn without_title_heading(body: &str, title: &str) -> String {
    let mut offset = 0;
    for line_with_end in body.split_inclusive('\n') {
        let line = line_with_end.trim_end_matches(['\r', '\n']).trim();
        if line.is_empty() || (line.starts_with("![") && line.ends_with(')')) {
            offset += line_with_end.len();
            continue;
        }
        let is_echo =
            line.strip_prefix("# ").map(str::trim) == Some(title.trim()) || line.eq_ignore_ascii_case(&format!("<h1>{}</h1>", title.trim()));
        if !is_echo {
            return body.to_string();
        }
        let after_heading = offset + line_with_end.len();
        let tail = body[after_heading..].trim_start_matches(['\r', '\n']);
        return format!("{}{tail}", &body[..offset]);
    }
    body.to_string()
}

/// Copies every `assets/...` a page names into that page's own `assets` folder.
///
/// A page owns its files, so each page that shows a picture gets its own copy rather than
/// linking across the notebook. The pictures themselves live in the repository under
/// `assets/demo`, attributed there, and this is the only place they are copied from: a
/// page that names one that is not there fails the build rather than shipping a hole.
fn copy_assets(dir: &Path, body: &str, art: &Path) -> Result<(), String> {
    for target in link_targets(body) {
        let Some(name) = target.strip_prefix("assets/") else { continue };
        if name.is_empty() || name.contains('/') || name.contains("..") {
            return Err(format!("{}: {target} is not a plain file name", dir.display()));
        }
        let from = art.join(name);
        if !from.is_file() {
            return Err(format!("{}: nothing at {}", dir.display(), from.display()));
        }
        let assets = dir.join("assets");
        fs::create_dir_all(&assets).map_err(|e| format!("cannot create {}: {e}", assets.display()))?;
        fs::copy(&from, assets.join(name)).map_err(|e| format!("cannot copy {}: {e}", from.display(),))?;
    }
    Ok(())
}

/// A drawing for a page: a few strokes written as NoteCraft's own ink file.
///
/// The demo should show what the pen leaves behind, and a page with ink in the folder is
/// the only honest way to show it. The strokes are drawn here with the same crate the pen
/// uses, so the file the demo ships is the file the pen would have written.
fn write_ink(dir: &Path) -> Result<(), String> {
    use notecraft_ink::{Dab, Drawing, Rgb, Stroke, Tool};
    let mut drawing = Drawing::new(820.0, 1100.0);

    // A hand-drawn underline under the page's first heading, and a tick beside it.
    let mut line = Stroke::new(Tool::Highlighter, Rgb(0xFF, 0xDD, 0x33), 14.0);
    for i in 0..=18 {
        let t = i as f32 / 18.0;
        line.add(Dab { x: 60.0 + t * 300.0, y: 96.0 + (t * 6.2).sin() * 2.5, pressure: 0.55 + t * 0.2 });
    }
    drawing.add(line);

    // Two strokes, not more: a stroke is stored as a filled outline, and an outline is
    // some 30 KB a stroke. Sixteen languages carry a copy of this page.
    let mut tick = Stroke::new(Tool::Pen, Rgb(0x1E, 0x8A, 0x44), 3.5);
    for i in 0..=6 {
        let t = i as f32 / 6.0;
        tick.add(Dab { x: 400.0 + t * 14.0, y: 84.0 + t * 16.0, pressure: 0.4 + t * 0.4 });
    }
    for i in 1..=9 {
        let t = i as f32 / 9.0;
        tick.add(Dab { x: 414.0 + t * 26.0, y: 100.0 - t * 30.0, pressure: 0.8 - t * 0.3 });
    }
    drawing.add(tick);

    let svg = notecraft_ink::svg::write(&drawing, notecraft_ink::svg::Flavour::Editable);
    write(&dir.join("ink.svg"), &svg)
}

/// A two-column sheet of every shape offered by the Draw tab.
fn write_shapes_ink(dir: &Path) -> Result<(), String> {
    use notecraft_ink::{Drawing, Rgb, Stroke, Tool};
    let mut drawing = Drawing::new(820.0, 800.0);
    for (index, shape) in notecraft_ink::shapes::Shape::ALL.into_iter().filter(|s| s.on_draw_tab()).enumerate() {
        let column = index % 2;
        let row = index / 2;
        let x = 160.0 + column as f32 * 420.0;
        let y = 300.0 + row as f32 * 100.0;
        let dabs = notecraft_ink::shapes::trace(shape, (x, y), (x + 80.0, y + 60.0), 0.75);
        let mut stroke = Stroke::new(Tool::Pen, Rgb(0x28, 0x57, 0x8a), 4.0);
        for dab in dabs {
            stroke.add(dab);
        }
        drawing.add(stroke);
    }
    let svg = notecraft_ink::svg::write(&drawing, notecraft_ink::svg::Flavour::Editable);
    write(&dir.join("ink.svg"), &svg)
}

/// Handwritten words and a small landscape, saved as editable pen strokes.
fn write_handwriting_ink(dir: &Path) -> Result<(), String> {
    use notecraft_ink::{Dab, Drawing, Rgb, Stroke, Tool};
    let mut drawing = Drawing::new(820.0, 700.0);
    let mut x = 70.0;
    for ch in "Meet me at 3".chars() {
        if ch == ' ' {
            x += 24.0;
            continue;
        }
        let paths: &[&[(f32, f32)]] = match ch {
            'M' => &[&[(0.0, 42.0), (0.0, 0.0), (14.0, 22.0), (28.0, 0.0), (28.0, 42.0)]],
            'e' => &[&[
                (27.0, 21.0),
                (4.0, 21.0),
                (6.0, 13.0),
                (14.0, 7.0),
                (22.0, 10.0),
                (27.0, 18.0),
                (25.0, 30.0),
                (17.0, 37.0),
                (9.0, 35.0),
                (4.0, 28.0),
            ]],
            't' => &[&[(14.0, 1.0), (14.0, 33.0), (19.0, 38.0), (25.0, 35.0)], &[(3.0, 13.0), (24.0, 13.0)]],
            'm' => &[&[(3.0, 39.0), (3.0, 12.0), (9.0, 7.0), (15.0, 13.0), (15.0, 39.0)], &[(15.0, 13.0), (22.0, 7.0), (29.0, 13.0), (29.0, 39.0)]],
            'a' => &[&[
                (25.0, 14.0),
                (20.0, 7.0),
                (11.0, 7.0),
                (4.0, 15.0),
                (3.0, 28.0),
                (10.0, 37.0),
                (19.0, 35.0),
                (25.0, 27.0),
                (25.0, 7.0),
                (25.0, 39.0),
            ]],
            '3' => &[&[
                (4.0, 8.0),
                (13.0, 2.0),
                (23.0, 7.0),
                (24.0, 15.0),
                (17.0, 20.0),
                (10.0, 21.0),
                (19.0, 22.0),
                (26.0, 29.0),
                (23.0, 37.0),
                (13.0, 41.0),
                (4.0, 36.0),
            ]],
            _ => &[],
        };
        for path in paths {
            let mut stroke = Stroke::new(Tool::Pen, Rgb(0x22, 0x4f, 0x78), 4.2);
            for (index, (px, py)) in path.iter().enumerate() {
                stroke.add(Dab { x: x + px * 1.25, y: 200.0 + py * 1.25, pressure: if index % 2 == 0 { 0.72 } else { 0.88 } });
            }
            drawing.add(stroke);
        }
        x += 40.0;
    }

    // A sun, rolling hills and lake ripples.
    let mut sun = Stroke::new(Tool::Pen, Rgb(0xd0, 0x70, 0x32), 3.5);
    for i in 0..=32 {
        let angle = i as f32 / 32.0 * std::f32::consts::TAU;
        sun.add(Dab { x: 640.0 + angle.cos() * 28.0, y: 340.0 + angle.sin() * 28.0, pressure: 0.7 });
    }
    drawing.add(sun);
    let lines: &[&[(f32, f32)]] = &[
        &[
            (60.0, 400.0),
            (130.0, 360.0),
            (200.0, 385.0),
            (270.0, 325.0),
            (350.0, 390.0),
            (425.0, 340.0),
            (505.0, 390.0),
            (580.0, 360.0),
            (670.0, 405.0),
            (760.0, 370.0),
        ],
        &[(65.0, 435.0), (170.0, 415.0), (260.0, 440.0), (370.0, 415.0), (500.0, 440.0), (625.0, 417.0), (760.0, 440.0)],
        &[(110.0, 500.0), (190.0, 490.0), (270.0, 502.0), (350.0, 490.0), (430.0, 502.0), (510.0, 490.0), (600.0, 502.0), (700.0, 490.0)],
        &[(130.0, 545.0), (220.0, 535.0), (310.0, 547.0), (400.0, 535.0), (490.0, 547.0), (580.0, 535.0), (680.0, 547.0)],
    ];
    for (index, line) in lines.iter().enumerate() {
        let colour = if index < 2 { Rgb(0x37, 0x76, 0x52) } else { Rgb(0x28, 0x65, 0x91) };
        let mut stroke = Stroke::new(Tool::Pen, colour, 3.8);
        for (i, (x, y)) in line.iter().enumerate() {
            stroke.add(Dab { x: *x, y: *y, pressure: if i % 2 == 0 { 0.68 } else { 0.82 } });
        }
        drawing.add(stroke);
    }
    let svg = notecraft_ink::svg::write(&drawing, notecraft_ink::svg::Flavour::Editable);
    write(&dir.join("ink.svg"), &svg)
}

/// A `_node.toml` in the form `docs/folder-format.md` section 4 describes.
fn node_toml(kind: &str, title: &str, id: &str, order: u32, format: Option<&str>, color: Option<&str>) -> String {
    let mut s = format!("kind = {}\ntitle = {}\nid = {}\n", kv::quote(kind), kv::quote(title), kv::quote(id));
    if let Some(f) = format {
        s.push_str(&format!("format = {}\n", kv::quote(f)));
    }
    s.push_str(&format!("order = {order}\n"));
    if let Some(c) = color {
        s.push_str(&format!("color = {}\n", kv::quote(c)));
    }
    s.push_str(&format!("created = {}\n", kv::quote(DATE)));
    s
}

/// A Markdown page with the front matter the store writes (section 3.2 of the format).
fn markdown_page(title: &str, id: &str, order: u32, dir: Option<&str>, body: &str, look: Look, justify: Option<&str>) -> String {
    let mut front = format!("---\nid: {id}\ntitle: {}\norder: {order}\ncreated: {DATE}\nupdated: {DATE}\n", kv::quote(title));
    if let Some(d) = dir {
        front.push_str(&format!("dir: {d}\n"));
    }
    if let Some(j) = justify {
        front.push_str(&format!("justify: {j}\n"));
    }
    if let Some(p) = look.paper {
        front.push_str(&format!("paper: {p}\n"));
    }
    if let Some(c) = look.colour {
        front.push_str(&format!("page-color: {c}\n"));
    }
    if let Some(b) = look.background {
        front.push_str(&format!("background: {b}\n"));
    }
    front.push_str("tags: []\n---\n\n");
    format!("{front}{}\n", body.trim_end())
}

/// The paper a demo page is drawn on and the colour behind it, so the notebook shows what
/// a page can look like as well as what it can say.
#[derive(Clone, Copy, Default)]
struct Look {
    paper: Option<&'static str>,
    colour: Option<&'static str>,
    background: Option<&'static str>,
}

/// Which pages are given paper of their own, by the folder they are written to. The rest
/// are drawn on the plain page the window opens with.
fn look_of(slug: &str) -> Look {
    match slug {
        // The page about writing is on ruled paper, as a page for writing on would be.
        "write-a-page" => Look { paper: Some("college"), colour: None, background: None },
        // The one about tags is squared, and a little warm, so the two show side by side
        // in the tree what paper and page colour do.
        "tag-a-line" => Look { paper: Some("grid-medium"), colour: Some("yellow"), background: None },
        // The one about making it yours is coloured, with no lines.
        "make-it-yours" => Look { paper: None, colour: Some("teal"), background: None },
        // The one about setting a picture as the background already has one: a leaf margin,
        // so the notebook shows the result, not only the steps.
        "page-background" => Look { paper: None, colour: None, background: Some("leaves-margin") },
        _ => Look::default(),
    }
}

/// An HTML page with the metadata in `<meta>` tags (section 3.1 of the format).
fn html_page(title: &str, id: &str, order: u32, dir: Option<&str>, body: &str, look: Look, justify: Option<&str>) -> String {
    let t = escape(title);
    let mut head = format!(
        "<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<title>{t}</title>\n<meta name=\"notecraft:id\" content=\"{id}\">\n<meta name=\"notecraft:order\" content=\"{order}\">\n<meta name=\"notecraft:created\" content=\"{DATE}\">\n<meta name=\"notecraft:updated\" content=\"{DATE}\">\n"
    );
    if let Some(d) = dir {
        head.push_str(&format!("<meta name=\"notecraft:dir\" content=\"{d}\">\n"));
    }
    if let Some(j) = justify {
        head.push_str(&format!("<meta name=\"notecraft:justify\" content=\"{j}\">\n"));
    }
    if let Some(p) = look.paper {
        head.push_str(&format!("<meta name=\"notecraft:paper\" content=\"{p}\">\n"));
    }
    if let Some(c) = look.colour {
        head.push_str(&format!("<meta name=\"notecraft:page-color\" content=\"{c}\">\n"));
    }
    if let Some(b) = look.background {
        head.push_str(&format!("<meta name=\"notecraft:background\" content=\"{b}\">\n"));
    }
    format!("{head}</head>\n<body>\n{}\n</body>\n</html>\n", body.trim())
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Every `NN-slug.md` or `NN-slug.html` in `dir`, in order.
fn read_sources(dir: &Path) -> Result<Vec<Source>, String> {
    let mut names: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "md" || x == "html"))
        .collect();
    names.sort();
    let mut out = Vec::new();
    for p in names {
        let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let (number, slug) = stem.split_once('-').ok_or_else(|| format!("{}: name it NN-slug.md", p.display()))?;
        let order: u32 = number.parse().map_err(|_| format!("{}: '{number}' is not a number", p.display()))?;
        if let Err(why) = names::validate_component(slug) {
            return Err(format!("{}: folder name '{slug}': {why}", p.display()));
        }
        let mut s = read_source(&p, order)?;
        s.slug = slug.to_string();
        out.push(s);
    }
    Ok(out)
}

/// One content file: a `title:` (and optional `dir:`) front matter, then the body.
fn read_source(path: &Path, order: u32) -> Result<Source, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let (front, body) = split_front(&text).ok_or_else(|| format!("{}: no front matter (a --- block with a title)", path.display()))?;
    let title = front_value(front, "title").ok_or_else(|| format!("{}: front matter has no title", path.display()))?;
    let dir = front_value(front, "dir");
    if let Some(d) = &dir
        && d != "rtl"
        && d != "ltr"
    {
        return Err(format!("{}: dir must be rtl or ltr, not '{d}'", path.display()));
    }
    let html = path.extension().is_some_and(|x| x == "html");
    let slug = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let body = body.trim_start_matches('\n').to_string();
    let justify = front_value(front, "justify");
    if let Some(line) = &justify {
        check_justify(path, line, html, &body)?;
    }
    let calendar = match front_value(front, "calendar") {
        None => None,
        Some(id) => Some((id.clone(), calendar_options(path, front, &id)?)),
    };
    Ok(Source { order, slug, title, html, dir, justify, body, calendar, columns: None })
}

/// A page says which of its paragraphs fill the column by their position among its blocks.
/// A number is only as good as the body it was counted against, so it is counted again here,
/// with the reader the editor itself uses: a number that has drifted onto a heading, a table
/// or off the end of the page stops the build.
fn check_justify(path: &Path, line: &str, html: bool, body: &str) -> Result<(), String> {
    let marked = notecraft_model::justify::parse(line);
    if marked.is_empty() {
        return Err(format!("{}: justify is block numbers separated by commas, not '{line}'", path.display()));
    }
    let format = if html { notecraft_model::PageFormat::Html } else { notecraft_model::PageFormat::Cmgfm };
    let blocks = notecraft_formats::boxes::read(format, body).0;
    for (at, _) in marked.marks() {
        match blocks.get(*at) {
            Some(notecraft_formats::Block::Paragraph(_, _)) => {}
            Some(other) => return Err(format!("{}: justify names block {at}, which is a {}, not a paragraph", path.display(), name_of(other))),
            None => return Err(format!("{}: justify names block {at}, and the page has {} blocks", path.display(), blocks.len())),
        }
    }
    Ok(())
}

/// What a block is, for an error message.
fn name_of(block: &notecraft_formats::Block) -> &'static str {
    use notecraft_formats::Block;
    match block {
        Block::Heading { .. } => "heading",
        Block::Paragraph(_, _) => "paragraph",
        Block::Item { .. } => "list item",
        Block::Quote(_, _) => "quote",
        Block::Code { .. } => "code block",
        Block::Table { .. } => "table",
        Block::Image { .. } => "picture",
        Block::MathBlock(_, _) => "equation",
        _ => "block of another kind",
    }
}

/// The lines between the first two `---` lines, and the rest.
fn split_front(text: &str) -> Option<(&str, &str)> {
    let rest = text.strip_prefix("---\n")?;
    let end = rest.find("\n---\n")?;
    Some((&rest[..end], &rest[end + 5..]))
}

fn front_value(front: &str, key: &str) -> Option<String> {
    front.lines().find_map(|l| l.split_once(':').filter(|(k, _)| k.trim() == key).map(|(_, v)| v.trim().trim_matches('"').to_string()))
}

/// A stable 20-hex-character id from a name: the shape the store uses, without the clock.
/// Two FNV-1a hashes over the name and its reverse, so two names never share an id by a
/// one-character slip.
fn id_for(name: &str) -> String {
    fn fnv(bytes: impl Iterator<Item = u8>) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    }
    let a = fnv(name.bytes());
    let b = fnv(name.bytes().rev());
    format!("{a:016x}{:04x}", (b & 0xffff) as u16)
}

/// The checker finds no problem, and every link in every page leads somewhere.
fn verify(out: &Path) -> Result<(), String> {
    let report = check::check_tree(out);
    if !report.problems.is_empty() {
        let list: Vec<String> = report.problems.iter().map(|p| format!("{}: {}", p.path.display(), p.message)).collect();
        return Err(format!("the checker found problems:\n  {}", list.join("\n  ")));
    }
    let root = out.parent().ok_or("the notebook has no parent folder")?;
    let mut broken = Vec::new();
    let mut checked = 0usize;
    for (page, text) in pages_under(out)? {
        for href in link_targets(&text) {
            checked += 1;
            match links::resolve(root, &page, &href) {
                Link::Node(_) | Link::File(_) | Link::Web(_) => {}
                Link::Missing(p) => broken.push(format!("{} -> {href} (nothing at {})", page.display(), p.display())),
                Link::Outside => broken.push(format!("{} -> {href} (outside the notebook)", page.display())),
            }
        }
    }
    if broken.is_empty() {
        println!("demo: {} nodes, {checked} links, all resolve", report.nodes);
        Ok(())
    } else {
        Err(format!("broken links:\n  {}", broken.join("\n  ")))
    }
}

fn verify_pair(out: &Path) -> Result<(), String> {
    verify(&out.join("html"))?;
    verify(&out.join("cmgfm"))
}

/// Every page folder under `dir` with the text of its file.
fn pages_under(dir: &Path) -> Result<Vec<(PathBuf, String)>, String> {
    let mut out = Vec::new();
    for child in notecraft_store::tree::child_dirs(dir) {
        if let Some((_, file)) = notecraft_store::tree::page_file(&child) {
            let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            out.push((child.clone(), text));
        }
        out.extend(pages_under(&child)?);
    }
    Ok(out)
}

/// Link targets in a page: `](target)` in Markdown, `href="..."` and `src="..."` in HTML.
fn link_targets(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find("](") {
        let after = &rest[i + 2..];
        let Some(end) = after.find(')') else { break };
        let target = after[..end].split_whitespace().next().unwrap_or("");
        if !target.is_empty() && !target.starts_with('#') {
            out.push(target.to_string());
        }
        rest = &after[end..];
    }
    for attr in ["href=\"", "src=\""] {
        let mut rest = text;
        while let Some(i) = rest.find(attr) {
            let after = &rest[i + attr.len()..];
            let Some(end) = after.find('"') else { break };
            let target = after[..end].trim();
            if !target.is_empty() && !target.starts_with('#') {
                out.push(target.to_string());
            }
            rest = &after[end..];
        }
    }
    out
}

/// Every file under `dir` by its relative path, with its bytes.
fn snapshot(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) -> Result<(), String> {
        let rd = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for e in rd.filter_map(|e| e.ok()) {
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, out)?;
            } else {
                let rel = p.strip_prefix(base).unwrap_or(&p).to_string_lossy().replace('\\', "/");
                out.insert(rel, fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?);
            }
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    if dir.exists() {
        walk(dir, dir, &mut out)?;
    }
    Ok(out)
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The repository's own art, which a page's pictures are copied from.
    fn art_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("..").join("assets").join("demo")
    }

    fn content_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("content")
    }

    fn scratch(label: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("notecraft-demo-test-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn ids_are_stable_and_distinct() {
        assert_eq!(id_for("notebook"), id_for("notebook"));
        assert_ne!(id_for("10-en/how-to/welcome"), id_for("11-es/how-to/welcome"));
        assert_ne!(id_for("ab"), id_for("ba"), "the reverse hash tells anagrams apart");
        assert_eq!(id_for("x").len(), 20);
        assert!(id_for("x").chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn the_language_table_is_sound() {
        let mut codes: Vec<&str> = LANGUAGES.iter().map(|l| l.code).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), LANGUAGES.len(), "no code twice");
        let mut numbers: Vec<u32> = LANGUAGES.iter().map(|l| l.number).collect();
        numbers.sort_unstable();
        numbers.dedup();
        assert_eq!(numbers.len(), LANGUAGES.len(), "no folder number twice");
        assert_eq!(LANGUAGES.iter().filter(|l| l.rtl).count(), 4, "Arabic, Persian, Urdu, Hebrew");
        for l in LANGUAGES {
            assert!(names::validate_component(&l.folder()).is_ok(), "{}", l.folder());
            assert!(["purple", "blue", "teal", "green", "yellow", "orange", "red", "magenta", "gray"].contains(&l.color), "{}: {}", l.code, l.color);
        }
    }

    #[test]
    fn content_files_parse_and_name_their_folders() {
        let en = read_sources(&content_dir().join("en")).expect("English content");
        assert!(en.len() >= 8, "eight pages at least, got {}", en.len());
        assert_eq!(en[0].slug, "welcome");
        assert_eq!(en[0].order, 10);
        assert!(en.iter().any(|s| s.html), "one page shows the HTML format");
        let orders: Vec<u32> = en.iter().map(|s| s.order).collect();
        let mut sorted = orders.clone();
        sorted.sort_unstable();
        assert_eq!(orders, sorted, "files are read in order");
        let start = read_source(&content_dir().join("start").join("welcome.html"), 10).expect("HTML start page");
        assert!(start.html, "the notebook opens on its preferred format");
        assert!(start.body.contains(LANGUAGES_MARK));
    }

    #[test]
    fn a_leading_banner_stays_first_without_repeating_the_page_title() {
        let body = "![Banner](assets/banner-start.png)\n\n# Welcome to NoteCraft\n\nWords on the page.\n";
        assert_eq!(without_title_heading(body, "Welcome to NoteCraft"), "![Banner](assets/banner-start.png)\n\nWords on the page.\n");
    }

    #[test]
    fn the_page_files_have_the_metadata_the_store_reads() {
        let md = markdown_page("A \"quoted\" title", "abc", 20, Some("rtl"), "# Body\n", Look::default(), Some("2, 5"));
        assert!(md.starts_with("---\nid: abc\ntitle: \"A \\\"quoted\\\" title\"\norder: 20\n"));
        assert!(md.contains("\ndir: rtl\n"));
        assert!(md.contains("\njustify: 2, 5\n"), "the justified paragraphs are a line in the head: {md}");
        assert!(md.ends_with("---\n\n# Body\n"));
        let html = html_page("A <b>", "abc", 10, None, "<p>x</p>", Look::default(), Some("0"));

        // A page given paper and a colour of its own carries both in its head.
        let dressed = markdown_page(
            "T",
            "id",
            10,
            None,
            "words
",
            Look { paper: Some("college"), colour: Some("yellow"), background: None },
            None,
        );
        assert!(
            dressed.contains(
                "
paper: college
"
            ) && dressed.contains(
                "
page-color: yellow
"
            ),
            "{dressed}"
        );
        let dressed_html = html_page("T", "id", 10, None, "<p>x</p>", Look { paper: Some("grid-medium"), colour: None, background: None }, None);
        assert!(dressed_html.contains("notecraft:paper"), "{dressed_html}");
        assert!(!dressed_html.contains("page-color"), "and says nothing about a colour it was not given");
        assert!(html.contains("<title>A &lt;b&gt;</title>"));
        assert!(html.contains("name=\"notecraft:id\" content=\"abc\""));
        assert!(!html.contains("notecraft:dir"));
        assert!(html.contains("notecraft:justify\" content=\"0\""), "the justified paragraphs are a meta tag: {html}");
        let node = node_toml("section-group", "Español", "id1", 30, None, Some("blue"));
        assert_eq!(
            node,
            "kind = \"section-group\"\ntitle = \"Español\"\nid = \"id1\"\norder = 30\ncolor = \"blue\"\ncreated = \"2026-10-18T00:00:00Z\"\n"
        );
    }

    #[test]
    fn link_targets_are_found_in_both_formats() {
        let md = "See [a](../a/) and [b](https://x.test \"t\") and [c](#top).";
        assert_eq!(link_targets(md), vec!["../a/", "https://x.test"]);
        let html = "<a href=\"../a/\">a</a> <img src=\"assets/p.png\"> <a href=\"#top\">t</a>";
        assert_eq!(link_targets(html), vec!["../a/", "assets/p.png"]);
    }

    /// Both full format editions build cleanly and contain the same tour. That a build is the
    /// same every time is checked by `cargo xtask demo-check`, which builds both editions afresh
    /// and compares them byte for byte with the checked-in notebook on every CI run.
    #[test]
    fn both_full_format_notebooks_build_cleanly() {
        let dir = scratch("build");
        let out = dir.join("DemoNotebook");
        let both = selected_formats("both").expect("both formats");
        let built = build(&content_dir(), &out, &art_dir(), "0.0.0-test", &both).expect("build");
        verify_pair(&out).expect("verify both notebooks");
        assert!(built.languages.contains(&"en".to_string()));
        let html = out.join("html");
        let cmgfm = out.join("cmgfm");
        let html_tree = notecraft_store::tree::load_tree(&html).expect("HTML notebook tree");
        let cmgfm_tree = notecraft_store::tree::load_tree(&cmgfm).expect("CMGFM notebook tree");
        assert_eq!(html_tree.info.title, NOTEBOOK_TITLE);
        assert_eq!(cmgfm_tree.info.title, NOTEBOOK_TITLE);
        assert_eq!(html_tree.info.format, Some(notecraft_model::PageFormat::Html));
        assert_eq!(cmgfm_tree.info.format, Some(notecraft_model::PageFormat::Cmgfm));
        assert_eq!(html_tree.children.len(), cmgfm_tree.children.len(), "both editions have the same top-level sections");
        let first = html_tree.children.first().expect("a first child");
        assert_eq!(first.info.title, START_TITLE, "the start section sorts first");
        assert_eq!(first.children.len(), 1);
        for (html_group, cmgfm_group) in html_tree.children.iter().zip(&cmgfm_tree.children) {
            assert_eq!(html_group.info.title, cmgfm_group.info.title);
            assert_eq!(html_group.children.len(), cmgfm_group.children.len(), "matching structure in {}", html_group.path.display());
            if html_group.info.kind == notecraft_model::NodeKind::SectionGroup {
                let folder = html_group.path.file_name().and_then(|name| name.to_str()).expect("language group folder");
                let language = LANGUAGES.iter().find(|language| language.folder() == folder).expect("known language group");
                // OCR remains optional for languages without authored OCR content.
                let expected = 1 + usize::from(content_dir().join(language.code).join(OCR_FOLDER).is_dir());
                assert_eq!(html_group.children.len(), expected, "sections in {}", html_group.path.display());
                assert!(html_group.children[0].children.len() >= 8, "the same pages in every language");
            }
        }
        let start = fs::read_to_string(html.join(START_FOLDER).join("welcome").join("index.html")).expect("HTML start page");
        assert!(start.contains("<li><a href=\"../../10-en/\">English</a></li>"), "{start}");
        assert!(start.contains("<li><a href=\"../../20-ar/\">العربية</a>, Arabic, right to left</li>"), "{start}");
        assert!(!start.contains(LANGUAGES_MARK));
        assert!(html.join("10-en").join("how-to").join("write-a-page").join("index.html").is_file());
        assert!(cmgfm.join("10-en").join("how-to").join("write-a-page").join("index.md").is_file());
        assert!(html.join("10-en").join("how-to").join("page-formats").join("index.html").is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    /// Two calendar pages in every language (owner, 2026-12-29): a month with notes on a ruled
    /// box, and a fiscal year. Both formats carry the same words, table layout and boxes, and
    /// the calendar is written in the page's own language.
    #[test]
    fn every_language_has_its_calendar_pages_in_both_formats() {
        let dir = scratch("calendars");
        let out = dir.join("DemoNotebook");
        build(&content_dir(), &out, &art_dir(), "0.0.0-test", &selected_formats("both").expect("both")).expect("build");
        for language in LANGUAGES.iter().filter(|l| content_dir().join(l.code).is_dir()) {
            for slug in ["monthly-with-notes", "fiscal-year"] {
                let page = |format: &str, file: &str| out.join(format).join(language.folder()).join(HOW_TO_FOLDER).join(slug).join(file);
                let html = fs::read_to_string(page("html", "index.html")).unwrap_or_else(|e| panic!("{} {slug} HTML: {e}", language.code));
                let md = fs::read_to_string(page("cmgfm", "index.md")).unwrap_or_else(|e| panic!("{} {slug} Markdown: {e}", language.code));
                assert!(html.contains("notecraft:columns"), "{} {slug}: the HTML page keeps its table layout", language.code);
                assert!(md.contains("\ncolumns: "), "{} {slug}: and the Markdown one", language.code);
                assert_eq!(html.matches("<table").count(), if slug == "fiscal-year" { 12 } else { 2 }, "{} {slug}", language.code);
                assert!(
                    html.contains("data-paper=\"college\"") && md.contains("data-paper=\"college\""),
                    "{} {slug}: notes on a ruled box",
                    language.code
                );
            }
        }
        let german =
            fs::read_to_string(out.join("cmgfm").join("13-de").join(HOW_TO_FOLDER).join("monthly-with-notes").join("index.md")).expect("German");
        assert!(german.contains("Januar 2027"), "written in German: {german}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_that_is_not_the_welcome_notebook_is_left_alone() {
        let dir = scratch("guard");
        let other = dir.join("Someone");
        fs::create_dir_all(&other).expect("dir");
        fs::write(other.join("_node.toml"), "kind = \"notebook\"\ntitle = \"Mine\"\nid = \"1\"\n").expect("node");
        let both = selected_formats("both").expect("both formats");
        let err = build_in_place(&content_dir(), &other, &art_dir(), "0.0.0-test", &both).expect_err("refused");
        assert!(err.contains("not touching it"), "{err}");
        assert!(other.join("_node.toml").is_file(), "nothing was deleted");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn individual_format_builds_write_only_the_selected_format() {
        // One language is enough to see which formats are written.
        let content = content_subset("single-format", &["en"]);
        let dir = content.parent().expect("scratch").to_path_buf();
        let out = dir.join("DemoNotebook");
        let html_only = selected_formats("html").expect("HTML selection");
        let built = build(&content, &out, &art_dir(), "0.0.0-test", &html_only).expect("HTML build");
        assert!(built.languages.contains(&"en".to_string()));
        verify(&out.join("html")).expect("HTML notebook verifies");
        assert!(!out.join("cmgfm").exists(), "CMGFM is not generated for an HTML-only request");

        let cmgfm_only = selected_formats("cmgfm").expect("CMGFM selection");
        let other_out = dir.join("CmgfmNotebook");
        build(&content, &other_out, &art_dir(), "0.0.0-test", &cmgfm_only).expect("CMGFM build");
        verify(&other_out.join("cmgfm")).expect("CMGFM notebook verifies");
        assert!(!other_out.join("html").exists(), "HTML is not generated for a CMGFM-only request");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn format_selection_rejects_unknown_values() {
        let err = selected_formats("markdown").expect_err("unknown format rejected");
        assert!(err.contains("Choose html, cmgfm, or both"), "{err}");
    }

    /// Copies a folder tree; the tests change a copy of the content, never the checked-in files.
    fn copy_tree(from: &Path, to: &Path) {
        fs::create_dir_all(to).expect("create");
        for entry in fs::read_dir(from).expect("read") {
            let entry = entry.expect("entry");
            let target = to.join(entry.file_name());
            if entry.file_type().expect("type").is_dir() {
                copy_tree(&entry.path(), &target);
            } else {
                fs::copy(entry.path(), &target).expect("copy");
            }
        }
    }

    /// A copy of the start page and the named languages only. Tests of how one language is
    /// built do not need the other languages, and building all of them took most of their time.
    fn content_subset(label: &str, languages: &[&str]) -> PathBuf {
        let dir = scratch(label);
        let content = dir.join("content");
        for folder in std::iter::once(&"start").chain(languages) {
            copy_tree(&content_dir().join(folder), &content.join(folder));
        }
        content
    }
}
