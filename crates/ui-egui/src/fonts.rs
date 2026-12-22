//! The fonts the window draws with.
//!
//! egui bundles faces that cover Latin, Greek and Cyrillic and nothing else, so Arabic,
//! Hebrew, Devanagari, Georgian, Chinese, Japanese and Korean letters come out as empty boxes. Its
//! proportional face is Ubuntu Light, which looks faint at interface sizes, so NoteCraft puts
//! Ubuntu Regular, the same family one weight up, in front of it (issue #841).
//! NoteCraft adds Noto faces (SIL Open Font License 1.1, texts in
//! `assets/fonts/OFL-*.txt`) as fallbacks behind the bundled ones: Latin text keeps its
//! family and line heights, and anything the first face has no glyph for falls through to the first of ours that has
//! it. The CJK face is 16 MB, most of the app's size; the owner chose to bundle it so a
//! notebook reads the same on every machine.
//!
//! Shaping itself is egui's: `epaint` shapes with harfrust, so once a face with the script is
//! present the letters join and a run of one direction is ordered correctly. A mixed line
//! goes through the bidi painter; see `docs/how-to/write-right-to-left.md`.

use std::collections::BTreeSet;
use std::sync::Arc;

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
pub mod system;

/// The name the Arabic face goes by inside egui; the others are in [`BUNDLED`].
pub const ARABIC_NAME: &str = "noto-naskh-arabic";

/// The faces NoteCraft bundles, in fallback order, with their bytes. The bytes live in the
/// text crate so the window and the text layer share one copy.
pub const BUNDLED: [(&str, &[u8]); notecraft_text::fonts::ALL.len()] = notecraft_text::fonts::ALL;

pub fn named_family(name: &str) -> egui::FontFamily {
    egui::FontFamily::Name(format!("notecraft-system-font:{name}").into())
}

const WEIGHTED_TITLE_FAMILY: &str = "notecraft-weighted-title";

/// The one format shared by the title editor and the visible right-to-left runs.
/// Named static faces keep their family and use the existing contrast treatment;
/// variable faces can also use their real bold weight.
pub(crate) fn page_title_format(ui: &egui::Ui, size: f32, color: egui::Color32, style: &notecraft_model::StyleDef) -> egui::TextFormat {
    let weighted = egui::FontFamily::Name(WEIGHTED_TITLE_FAMILY.into());
    let family = ui.ctx().fonts(|fonts| {
        let known = &fonts.definitions().families;
        style
            .font_family
            .as_deref()
            .map(named_family)
            .filter(|name| known.contains_key(name))
            .unwrap_or_else(|| if style.bold && known.contains_key(&weighted) { weighted } else { egui::FontFamily::Proportional })
    });
    let coords = if style.bold { egui::epaint::text::VariationCoords::new([(b"wght", 700.0)]) } else { Default::default() };
    egui::TextFormat { font_id: egui::FontId::new(size, family), color, italics: style.italic, coords, ..Default::default() }
}

/// Report missing Indic code points in the default editor font without
/// substituting anything in the document. Unicode script names identify the
/// affected ranges even when the font cannot display a native sample.
pub(crate) fn missing_scripts(ctx: &egui::Context, title: &str, blocks: &[notecraft_formats::Block]) -> Vec<&'static str> {
    use notecraft_formats::Block;
    const SCRIPTS: [&str; 10] = ["Devanagari", "Bengali", "Gurmukhi", "Gujarati", "Oriya", "Tamil", "Telugu", "Kannada", "Malayalam", "Sinhala"];
    // Inspect parsed runs so encoded text counts and markup and link destinations do not.
    // Deduplicate before asking the font system, and skip it entirely for unrelated scripts.
    let mut letters = BTreeSet::new();
    let mut scan = |text: &str| {
        if !text.is_ascii() {
            letters.extend(text.chars().filter(|c| ('\u{0900}'..='\u{0DFF}').contains(c)));
        }
    };
    scan(title);
    for block in blocks {
        match block {
            Block::Paragraph(spans, _) | Block::Heading { spans, .. } | Block::Item { spans, .. } | Block::Quote(spans, _) => {
                for span in spans {
                    scan(&span.text);
                }
            }
            Block::Table { head, rows, .. } => {
                for span in head.iter().chain(rows.iter().flatten()).flatten() {
                    scan(&span.text);
                }
            }
            Block::Code { text, .. } | Block::MathBlock(text, _) => scan(text),
            Block::Image { alt, .. } | Block::Drawing { alt, .. } => scan(alt),
            Block::Rule(_) => {}
        }
    }
    if letters.is_empty() {
        return Vec::new();
    }
    let mut missing = BTreeSet::new();
    let font = egui::FontId::proportional(14.0);
    ctx.fonts_mut(|fonts| {
        for c in letters {
            let script = SCRIPTS[(c as usize - 0x0900) / 128];
            if !missing.contains(script) && !fonts.has_glyph(&font, c) {
                missing.insert(script);
            }
        }
    });
    missing.into_iter().collect()
}

pub fn page_families(blocks: &[notecraft_formats::Block]) -> BTreeSet<String> {
    use notecraft_formats::Block;
    let mut families = BTreeSet::new();
    let mut collect = |spans: &[notecraft_formats::markdown::Span]| {
        families.extend(spans.iter().filter_map(|span| span.font_family.clone()));
    };
    for block in blocks {
        match block {
            Block::Paragraph(spans, _) | Block::Heading { spans, .. } | Block::Item { spans, .. } | Block::Quote(spans, _) => collect(spans),
            Block::Table { head, rows, .. } => {
                for cell in head.iter().chain(rows.iter().flatten()) {
                    collect(cell);
                }
            }
            _ => {}
        }
    }
    families
}

/// One read of the installed fonts: the catalogue, or why it could not be read.
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
type CatalogRead = Result<std::sync::Arc<system::Catalog>, String>;

/// The latest read, with the ticket it was started under. A read publishes only when its ticket is
/// newer than the one published, so a slow older read cannot replace a newer font list.
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
static CATALOG: std::sync::Mutex<Option<(u64, std::sync::Arc<CatalogRead>)>> = std::sync::Mutex::new(None);

/// Hands out the tickets: each read takes the next one when it starts.
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
static NEXT_TICKET: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
fn current() -> Option<std::sync::Arc<CatalogRead>> {
    CATALOG.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref().map(|(_, read)| read.clone())
}

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
fn take_ticket() -> u64 {
    NEXT_TICKET.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Publishes a read unless a newer one is already published. Returns the read that is current
/// afterwards.
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
fn publish(ticket: u64, result: CatalogRead) -> std::sync::Arc<CatalogRead> {
    let read = std::sync::Arc::new(result);
    let published = {
        let mut published = CATALOG.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        match published.as_ref() {
            Some((newer, current)) if *newer > ticket => current.clone(),
            _ => {
                *published = Some((ticket, read.clone()));
                GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                read
            }
        }
    };
    // A read that finishes in the background wakes the window, so the new list appears at once.
    if let Some(ctx) = WAKE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref() {
        ctx.request_repaint();
    }
    published
}

/// Counts the published catalogue reads. A font that failed under an older read is tried again
/// once a newer read is published (after Add Font, for example).
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
static GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The window to wake when a background read finishes. Set by the window as it draws.
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
static WAKE: std::sync::Mutex<Option<egui::Context>> = std::sync::Mutex::new(None);

/// Remembers the window so that a background read can wake it.
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
pub fn keep_awake(ctx: &egui::Context) {
    *WAKE.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(ctx.clone());
}

/// Reads the installed fonts on a background thread, so the window never waits for it. Listing
/// every font takes a while on some machines.
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
pub fn start_catalog() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let ticket = take_ticket();
        std::thread::spawn(move || {
            if current().is_none() {
                publish(ticket, system::Catalog::discover().map(std::sync::Arc::new));
            }
        });
    });
}

/// Reads the installed fonts again on a background thread, after a font was added. The list shows
/// the previous read until this one is ready, then asks the window to draw again.
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
pub fn rescan_in_background(ctx: egui::Context) {
    let ticket = take_ticket();
    std::thread::spawn(move || {
        let started = std::time::Instant::now();
        let result = system::Catalog::discover().map(std::sync::Arc::new);
        let families = result.as_ref().map_or(0, |catalog| catalog.families().len());
        crate::usage::record(
            crate::usage::Level::Usage,
            "font_catalog_read",
            &[("families", &families.to_string()), ("ms", &started.elapsed().as_millis().to_string())],
        );
        publish(ticket, result);
        ctx.request_repaint();
    });
}

/// The installed fonts, or `None` while they are still being read. Never blocks.
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
pub fn catalog_if_ready() -> Option<Result<std::sync::Arc<system::Catalog>, String>> {
    current().map(|read| (*read).clone())
}

/// The installed fonts. Waits for the background read if it is not finished (used when a font is
/// installed, which is rare).
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
pub fn system_catalog() -> Result<std::sync::Arc<system::Catalog>, String> {
    if let Some(read) = current() {
        return (*read).clone();
    }
    let ticket = take_ticket();
    (*publish(ticket, system::Catalog::discover().map(std::sync::Arc::new))).clone()
}

/// The faces read in the background: each family's loaded bytes, or the reason it failed, and the
/// families being read now. Kept for the whole run, so every window can add the faces it needs.
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
#[derive(Default)]
struct Loads {
    loaded: std::collections::BTreeMap<String, Result<Arc<egui::FontData>, String>>,
    loading: BTreeSet<String>,
}

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
static LOADS: std::sync::Mutex<Option<Loads>> = std::sync::Mutex::new(None);

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
fn with_loads<T>(f: impl FnOnce(&mut Loads) -> T) -> T {
    let mut guard = LOADS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    f(guard.get_or_insert_with(Loads::default))
}

/// Reads the bytes of one family on a background thread. Only the window's thread changes a font
/// set, so this does not stall scrolling.
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
fn start_loading(ctx: &egui::Context, catalog: std::sync::Arc<system::Catalog>, family: String) {
    with_loads(|loads| loads.loading.insert(family.clone()));
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        // A panic while reading the font must not leave its name marked as loading for good.
        let loaded = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| catalog.load(&family)))
            .unwrap_or_else(|_| Err(format!("reading the font {family:?} failed")))
            .map(Arc::new);
        with_loads(|loads| {
            loads.loading.remove(&family);
            loads.loaded.insert(family, loaded);
        });
        ctx.request_repaint();
    });
}

/// Register fonts used by a page once per context, returning names that could not be loaded. Never
/// blocks: a family not yet read is asked for now and drawn in its own font from a later frame.
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
pub fn ensure_page_fonts(ctx: &egui::Context, families: &BTreeSet<String>) -> Vec<String> {
    keep_awake(ctx);
    let id = egui::Id::new("notecraft-page-font-results");
    let seen = egui::Id::new("notecraft-page-font-generation");
    let generation = GENERATION.load(std::sync::atomic::Ordering::Relaxed);
    let mut results = ctx.data(|data| data.get_temp::<std::collections::BTreeMap<String, bool>>(id).unwrap_or_default());
    // A newer catalogue read may have the font a failed request was missing: ask again.
    if ctx.data(|data| data.get_temp::<u64>(seen)) != Some(generation) {
        results.retain(|_, ok| *ok);
        ctx.data_mut(|data| data.insert_temp(seen, generation));
    }
    let catalog = catalog_if_ready();
    let mut added = false;
    let mut definitions: Option<egui::FontDefinitions> = None;
    for family in families {
        if results.contains_key(family) {
            continue;
        }
        let read = with_loads(|loads| loads.loaded.get(family).cloned());
        match read {
            Some(Ok(data)) => {
                let definitions = definitions.get_or_insert_with(|| ctx.fonts(|fonts| fonts.definitions().clone()));
                match system::insert_face_arc(definitions, family, data) {
                    Ok(_) => {
                        added = true;
                        results.insert(family.clone(), true);
                    }
                    Err(error) => {
                        log::warn!("Could not load page font {family:?}: {error}");
                        results.insert(family.clone(), false);
                    }
                }
            }
            Some(Err(error)) => {
                log::warn!("Could not load page font {family:?}: {error}");
                results.insert(family.clone(), false);
            }
            None => match &catalog {
                // The installed fonts could not be read at all: report the font, rather than wait.
                Some(Err(error)) => {
                    log::warn!("Could not load page font {family:?}: {error}");
                    results.insert(family.clone(), false);
                }
                Some(Ok(read)) => {
                    if !with_loads(|loads| loads.loading.contains(family)) {
                        start_loading(ctx, read.clone(), family.clone());
                    }
                }
                // Not read yet: start that (once), and ask for this name on a later frame.
                None => start_catalog(),
            },
        }
    }
    if let Some(definitions) = definitions
        && added
    {
        ctx.set_fonts(definitions);
        ctx.request_repaint();
    }
    ctx.data_mut(|data| data.insert_temp(id, results.clone()));
    families.iter().filter(|family| results.get(*family) == Some(&false)).cloned().collect()
}

/// Off the desktop there are no installed fonts to add.
#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
pub fn ensure_page_fonts(ctx: &egui::Context, families: &BTreeSet<String>) -> Vec<String> {
    let _ = ctx;
    families.iter().cloned().collect()
}

/// The emoji face the system ships, if it has one. Windows keeps Segoe UI Emoji in its fonts folder.
#[cfg(windows)]
fn system_emoji_face() -> Option<Vec<u8>> {
    let dir = std::env::var_os("SystemRoot").map(std::path::PathBuf::from).unwrap_or_else(|| "C:\\Windows".into());
    std::fs::read(dir.join("Fonts").join("seguiemj.ttf")).ok()
}

#[cfg(not(windows))]
fn system_emoji_face() -> Option<Vec<u8>> {
    None
}

/// Whether the interface is drawn in Chinese on this thread.
fn chinese_interface() -> bool {
    cjk_interface() == Some("zh")
}

/// Whether the interface is drawn in Japanese on this thread.
fn japanese_interface() -> bool {
    cjk_interface() == Some("ja")
}

/// The CJK interface language with its own system face, if any: Chinese or Japanese.
/// The browser adds its CJK font after first paint. A language change has no
/// system face to swap there, and replacing the atlas would discard the download.
fn cjk_interface() -> Option<&'static str> {
    if cfg!(target_arch = "wasm32") {
        return None;
    }
    let code = crate::i18n::current_code();
    if code.starts_with("zh") {
        Some("zh")
    } else if code.starts_with("ja") {
        Some("ja")
    } else {
        None
    }
}

/// The name Ubuntu Regular, the interface's Latin, Greek and Cyrillic face, goes by inside egui.
pub const INTERFACE_NAME: &str = "ubuntu-regular";

/// The name the Windows Chinese interface face goes by inside egui.
pub const CHINESE_UI_NAME: &str = "system-chinese-ui";

/// The name the system Japanese interface face goes by inside egui.
pub const JAPANESE_UI_NAME: &str = "system-japanese-ui";

/// Microsoft YaHei, the face Windows draws its own Chinese interface with, read at run time and
/// never bundled (issue #788). It is hinted for the screen, where the bundled Noto Sans CJK SC
/// looks soft at interface sizes.
#[cfg(windows)]
fn system_chinese_face() -> Option<Vec<u8>> {
    let dir = std::env::var_os("SystemRoot").map(std::path::PathBuf::from).unwrap_or_else(|| "C:\\Windows".into());
    // Windows 8 and later ship a collection; Windows 7 a single face.
    ["msyh.ttc", "msyh.ttf"].iter().find_map(|name| std::fs::read(dir.join("Fonts").join(name)).ok())
}

#[cfg(not(windows))]
fn system_chinese_face() -> Option<Vec<u8>> {
    None
}

/// The Windows Japanese candidates, in order: file name and the face inside the collection.
/// BIZ UDPGothic is the second face of `BIZ-UDGothicR.ttc`, after BIZ UDGothic.
#[cfg(any(windows, all(test, target_os = "linux")))]
const WINDOWS_JAPANESE_CANDIDATES: [(&str, u32); 4] = [("BIZ-UDGothicR.ttc", 1), ("YuGothM.ttc", 0), ("YuGothR.ttc", 0), ("meiryo.ttc", 0)];

/// Where Linux distributions keep the Japanese candidates. Debian and Ubuntu put the Noto CJK
/// collection under `opentype/noto`; Arch puts it under `noto-cjk`.
#[cfg(any(target_os = "linux", all(test, windows)))]
const LINUX_JAPANESE_DIRS: [&str; 6] = [
    "/usr/share/fonts/opentype/noto",
    "/usr/share/fonts/noto-cjk",
    "/usr/share/fonts",
    "/usr/local/share/fonts",
    "/usr/share/fonts/opentype",
    "/usr/share/fonts/truetype",
];

/// The Linux Japanese candidates, in order: file name and the face inside the collection.
/// The Japanese face is the first face of `NotoSansCJK-Regular.ttc`.
#[cfg(any(target_os = "linux", all(test, windows)))]
const LINUX_JAPANESE_CANDIDATES: [(&str, u32); 6] = [
    ("BIZUDPGothic-Regular.ttf", 0),
    ("NotoSansCJKjp-Regular.otf", 0),
    ("NotoSansCJK-JP.ttc", 0),
    ("NotoSansJP-Regular.otf", 0),
    ("NotoSansJP-Regular.ttf", 0),
    ("NotoSansCJK-Regular.ttc", 0),
];

/// The face at `index` in `bytes`, when it parses and can draw kana. A readable but unusable
/// host file is rejected here, so the loader tries the next candidate and the bundled CJK
/// face stays the fallback instead of the renderer failing on the bad file.
#[cfg(any(windows, target_os = "linux"))]
fn usable_japanese_face(bytes: Vec<u8>, index: u32) -> Option<egui::FontData> {
    let face = ttf_parser::Face::parse(&bytes, index).ok()?;
    face.glyph_index('あ')?;
    let mut data = egui::FontData::from_owned(bytes);
    data.index = index;
    Some(data)
}

/// A Japanese face the system ships, read at run time and never bundled (issue #1072).
/// Without it Japanese text falls through to the bundled Noto Sans CJK SC, whose kanji
/// use Simplified Chinese glyph forms. BIZ UDPGothic is the face the reporter asked for
/// and Windows ships it; Yu Gothic and Meiryo are the older Windows fallbacks. Linux
/// distributions ship Noto Sans CJK JP or Noto Sans JP under the usual font folders.
fn system_japanese_face() -> Option<egui::FontData> {
    #[cfg(windows)]
    {
        let dir = std::env::var_os("SystemRoot").map(std::path::PathBuf::from).unwrap_or_else(|| "C:\\Windows".into());
        WINDOWS_JAPANESE_CANDIDATES.iter().find_map(|(name, index)| usable_japanese_face(std::fs::read(dir.join("Fonts").join(name)).ok()?, *index))
    }
    #[cfg(target_os = "linux")]
    {
        // The user's own font folder comes first, then the system folders.
        let mut dirs: Vec<std::path::PathBuf> = Vec::new();
        if let Some(home) = std::env::var_os("HOME") {
            dirs.push(std::path::PathBuf::from(home).join(".local/share/fonts"));
        }
        dirs.extend(LINUX_JAPANESE_DIRS.iter().map(std::path::PathBuf::from));
        LINUX_JAPANESE_CANDIDATES
            .iter()
            .find_map(|(name, index)| dirs.iter().find_map(|dir| usable_japanese_face(std::fs::read(dir.join(name)).ok()?, *index)))
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        None
    }
}

/// egui's own definitions plus the faces NoteCraft adds. With the interface in Chinese on
/// Windows, Microsoft YaHei draws the Chinese characters ahead of the bundled CJK face;
/// with the interface in Japanese, a system Japanese face does the same (issue #1072).
pub fn definitions() -> egui::FontDefinitions {
    if chinese_interface() {
        definitions_with_named(system_chinese_face().map(egui::FontData::from_owned), CHINESE_UI_NAME)
    } else if japanese_interface() {
        definitions_with_named(system_japanese_face(), JAPANESE_UI_NAME)
    } else {
        definitions_with(None)
    }
}

fn definitions_with(chinese: Option<Vec<u8>>) -> egui::FontDefinitions {
    definitions_with_named(chinese.map(egui::FontData::from_owned), CHINESE_UI_NAME)
}

/// The definitions, with `face` as the system CJK interface face when there is one. It goes
/// just before the bundled CJK face, so Latin text, emoji and the other scripts are unchanged and
/// a character it lacks still falls through to the bundled face.
fn definitions_with_named(face: Option<egui::FontData>, face_name: &str) -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    // Ubuntu Regular in front of egui's Ubuntu Light (issue #841), placed and sized as egui
    // places and sizes the Light face, so only the strokes change.
    let tweak = fonts.font_data.get("Ubuntu-Light").map(|light| light.tweak.clone()).unwrap_or_default();
    fonts.font_data.insert(INTERFACE_NAME.to_owned(), Arc::new(egui::FontData::from_static(notecraft_text::fonts::INTERFACE).tweak(tweak)));
    fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, INTERFACE_NAME.to_owned());
    // Emoji come from the operating system's own emoji face, read at run time and never
    // bundled. It goes before our faces, so the faces we ship stay last, in order. On Windows
    // that is Segoe UI Emoji; elsewhere there is none yet.
    if let Some(bytes) = system_emoji_face() {
        let name = "system-emoji".to_owned();
        fonts.font_data.insert(name.clone(), Arc::new(egui::FontData::from_owned(bytes)));
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts.families.entry(family).or_default().push(name.clone());
        }
    }
    // Where there is no system emoji face, NoteCraft's own Twemoji colour font is the last resort. It goes
    // before our other faces, which stay last in order.
    fonts.font_data.insert("twemoji-mozilla".to_owned(), Arc::new(egui::FontData::from_static(notecraft_text::fonts::EMOJI)));
    // Noto Emoji, the monochrome face, comes after the colour one for the symbols that have no colour face.
    fonts.font_data.insert("noto-emoji-mono".to_owned(), Arc::new(egui::FontData::from_static(notecraft_text::fonts::EMOJI_MONO)));
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts.families.entry(family.clone()).or_default().push("twemoji-mozilla".to_owned());
        fonts.families.entry(family).or_default().push("noto-emoji-mono".to_owned());
    }
    if let Some(data) = face {
        fonts.font_data.insert(face_name.to_owned(), Arc::new(data));
    }
    for (name, bytes) in BUNDLED {
        if name == "noto-sans-cjk-sc" && fonts.font_data.contains_key(face_name) {
            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts.families.entry(family).or_default().push(face_name.to_owned());
            }
        }
        let mut face = egui::FontData::from_static(bytes);
        // Noto Sans Hebrew defaults to Thin (wght=100). Select Regular, as for Latin,
        // without changing the bundled font bytes, fallback order or the document font pipeline.
        if name == "noto-sans-hebrew" {
            face.tweak.coords = egui::epaint::text::VariationCoords::new([(b"wght", 400.0)]);
        }
        fonts.font_data.insert(name.to_owned(), Arc::new(face));
        // Last in each list: a fallback, used only for characters the faces before it lack.
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts.families.entry(family).or_default().push(name.to_owned());
        }
    }
    // The default Ubuntu face is static. Give weighted titles a variable Latin
    // face while retaining all of the normal script and emoji fallbacks.
    let weighted_name = WEIGHTED_TITLE_FAMILY.to_owned();
    fonts.font_data.insert(weighted_name.clone(), Arc::new(egui::FontData::from_static(include_bytes!("../../../assets/fonts/NotoSans.ttf"))));
    let mut title_faces = vec![weighted_name];
    title_faces.extend(fonts.families.get(&egui::FontFamily::Proportional).into_iter().flatten().cloned());
    fonts.families.insert(egui::FontFamily::Name(WEIGHTED_TITLE_FAMILY.into()), title_faces);
    // The KaTeX maths faces, each in a family of its own, `katex-<face>`: an equation names the
    // face a glyph comes from, and nothing falls back to them or from them.
    for (face, bytes) in notecraft_text::katex::FACES {
        let name = format!("katex-{face}");
        fonts.font_data.insert(name.clone(), Arc::new(egui::FontData::from_static(bytes)));
        fonts.families.insert(egui::FontFamily::Name(name.clone().into()), vec![name]);
    }
    fonts
}

/// Carries the page fonts a context already loaded into a fresh set of definitions. A
/// language switch reinstalls the interface faces; without this the page families would be
/// dropped while `ensure_page_fonts` still counts them as loaded, so page text would fall
/// back to its default style until the window is recreated. The families this context
/// loaded are rebuilt from the shared load cache, so installing before the first frame
/// (printing does) never has to read the context's current font set.
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
fn preserve_page_fonts(ctx: &egui::Context, fonts: &mut egui::FontDefinitions) {
    let id = egui::Id::new("notecraft-page-font-results");
    let results = ctx.data(|data| data.get_temp::<std::collections::BTreeMap<String, bool>>(id).unwrap_or_default());
    for (family, loaded) in results {
        if !loaded {
            continue;
        }
        if let Some(Ok(data)) = with_loads(|loads| loads.loaded.get(&family).cloned()) {
            let _ = system::insert_face_arc(fonts, &family, data);
        }
    }
}

/// Off the desktop no page fonts are loaded, so there is nothing to carry over.
#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
fn preserve_page_fonts(_ctx: &egui::Context, _fonts: &mut egui::FontDefinitions) {}

/// Installs them in a context. Rebuilding the atlas is not cheap, so the window does this
/// once; `installed` says whether it has been done for this context.
pub fn install(ctx: &egui::Context) {
    let cjk = cjk_interface();
    let mut fonts = definitions();
    preserve_page_fonts(ctx, &mut fonts);
    ctx.set_fonts(fonts);
    ctx.data_mut(|d| d.insert_temp(installed_id(), cjk));
}

pub fn installed(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<Option<&'static str>>(installed_id()).is_some())
}

/// The CJK interface language the context's faces were installed for, if any.
fn installed_for_cjk(ctx: &egui::Context) -> Option<Option<&'static str>> {
    ctx.data(|d| d.get_temp::<Option<&'static str>>(installed_id()))
}

fn installed_id() -> egui::Id {
    egui::Id::new("notecraft-fonts-installed")
}

/// Installs them unless this context already has them for the current interface language.
/// Switching the interface to or from Chinese or Japanese installs them again, so the
/// system CJK face follows.
pub fn install_once(ctx: &egui::Context) {
    if installed_for_cjk(ctx) != Some(cjk_interface()) {
        install(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bold_title_uses_a_real_weight_in_both_layout_directions() {
        let ctx = egui::Context::default();
        install(&ctx);
        let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| {
            let mut style = notecraft_model::StyleDef::new(24.0);
            style.bold = true;
            style.italic = true;
            let format = page_title_format(ui, 24.0, egui::Color32::LIGHT_BLUE, &style);
            assert_eq!(format.font_id.family, egui::FontFamily::Name(WEIGHTED_TITLE_FAMILY.into()));
            assert_eq!(format.coords, egui::epaint::text::VariationCoords::new([(b"wght", 700.0)]));
            let first_face = ui.fonts(|f| f.definitions().font_data[WEIGHTED_TITLE_FAMILY].clone());
            assert!(
                first_face
                    .variation_axes()
                    .iter()
                    .any(|axis| axis.tag == egui::epaint::text::Tag::from_u32(u32::from_be_bytes(*b"wght")) && axis.range.max >= 700.0)
            );
            for (text, rtl) in [("Notebook", false), ("שלום", true)] {
                let align = if rtl { egui::Align::RIGHT } else { egui::Align::LEFT };
                let galley = crate::bidi::title_galley(ui, text, &format, 360.0, align, rtl);
                let used = &galley.job.sections[0].format;
                assert_eq!(used.coords, format.coords);
                assert_eq!(used.color, format.color);
                assert!(used.italics);
                assert_eq!(used.font_id, format.font_id);
                if rtl {
                    let pieces = [(0..text.len(), format.clone())];
                    let (painted, _) = crate::bidi::runs(ui, text, &pieces, 24.0, 360.0, Some(notecraft_model::Dir::Rtl));
                    assert!(!painted.is_empty());
                    assert!(painted.iter().all(|run| run.galley.job.sections.iter().all(|section| section.format.coords == format.coords)));
                }
            }
        });
        frame.textures_delta.clear();
    }

    #[test]
    fn page_font_requests_cover_tables_and_report_missing_families() {
        use notecraft_formats::markdown::{Block, Span};
        let named = |text: &str, name: &str| Span { text: text.into(), font_family: Some(name.into()), ..Span::default() };
        let blocks = vec![
            Block::Paragraph(vec![named("text", "No such NoteCraft family 928474")], Vec::new()),
            Block::Table { head: vec![vec![named("head", "No such NoteCraft family 928474")]], rows: vec![], emoji: Vec::new() },
        ];
        let families = page_families(&blocks);
        assert_eq!(families.len(), 1);
        let ctx = egui::Context::default();
        // Fonts load on background threads now, so the frames are run until the failure shows.
        let mut failures = Vec::new();
        // A time limit, not a count: a slow machine still gets the time it needs.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while std::time::Instant::now() < deadline {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                install_once(ui.ctx());
                failures = ensure_page_fonts(ui.ctx(), &families);
            });
            output.textures_delta.clear();
            if !failures.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(failures.len(), 1);
        assert!(failures[0].contains("No such NoteCraft family 928474"));
    }

    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
    #[test]
    fn a_real_font_can_be_catalogued_and_installed_with_fallbacks() {
        let mut database = fontdb::Database::new();
        database.load_font_data(BUNDLED[0].1.to_vec());
        let catalog = super::system::Catalog::from_database(database);
        let family = catalog.families().first().expect("bundled font has a family name").clone();
        let mut fonts = definitions();
        let selected = catalog.install(&family, &mut fonts).expect("install the real font");
        let chain = fonts.families.get(&selected).expect("named family");
        assert!(chain.len() > 1, "the selected face retains the normal fallbacks");
        let face = fonts.font_data.get(&chain[0]).expect("selected font data");
        assert_eq!(face.bytes(), BUNDLED[0].1);
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts);
        let mut output = ctx.run_ui(egui::RawInput::default(), |_| {});
        output.textures_delta.clear();
        assert!(ctx.fonts_mut(|f| f.has_glyphs(&egui::FontId::new(14.0, selected), "abc")));
        assert!(catalog.install("not a real family", &mut definitions()).is_err());
    }

    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
    #[test]
    fn desktop_font_discovery_reports_its_result_and_can_load_a_discovered_face() {
        match super::system::Catalog::discover() {
            Ok(catalog) => {
                let family = catalog.families().first().expect("a discovered catalog is not empty");
                let mut definitions = definitions();
                let installed = catalog.install(family, &mut definitions).expect("a discovered font can be read");
                assert!(definitions.families.contains_key(&installed));
                eprintln!("Discovered {} installed font families and loaded one face", catalog.families().len());
            }
            Err(error) => {
                assert!(!error.is_empty(), "a missing system catalog reports why");
                eprintln!("System font discovery unavailable: {error}");
            }
        }
    }

    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
    #[test]
    fn a_page_registers_an_installed_system_font_in_the_context() {
        let Ok(catalog) = super::system::Catalog::discover() else {
            eprintln!("No system fonts are available for this platform test");
            return;
        };
        let family = catalog.families().first().expect("a discovered catalog is not empty").clone();
        let wanted = std::collections::BTreeSet::from([family.clone()]);
        let ctx = egui::Context::default();
        // The bytes load on a background thread; run frames until the family is registered.
        // A time limit, not a count: a slow machine still gets the time it needs.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while std::time::Instant::now() < deadline {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                install_once(ui.ctx());
                assert!(ensure_page_fonts(ui.ctx(), &wanted).is_empty(), "the page's installed font loads");
            });
            output.textures_delta.clear();
            if ctx.fonts(|fonts| fonts.definitions().families.contains_key(&named_family(&family))) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            assert!(ui.ctx().fonts(|fonts| fonts.definitions().families.contains_key(&named_family(&family))));
            for (name, _) in BUNDLED {
                assert!(ui.ctx().fonts(|fonts| fonts.definitions().font_data.contains_key(name)), "page fonts must preserve bundled face {name}");
            }
            assert!(ensure_page_fonts(ui.ctx(), &wanted).is_empty());
        });
        output.textures_delta.clear();
    }

    #[test]
    fn our_faces_are_fallbacks_not_replacements() {
        let fonts = definitions();
        for (name, _) in BUNDLED {
            assert!(fonts.font_data.contains_key(name), "{name} is missing");
        }
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            let list = fonts.families.get(&family).cloned().unwrap_or_default();
            assert!(list.len() > BUNDLED.len(), "{family:?} lost egui's own faces");
            let tail: Vec<&str> = list.iter().rev().take(BUNDLED.len()).rev().map(String::as_str).collect();
            let want: Vec<&str> = BUNDLED.iter().map(|(n, _)| *n).collect();
            assert_eq!(tail, want, "{family:?}: ours must come last, in order");
        }
    }

    #[test]
    fn the_interface_draws_latin_text_in_ubuntu_regular_with_the_lights_line_height() {
        // Issue #841: egui's Ubuntu Light is a thin weight, and the interface looked faint and
        // blurry next to the system's text. Ubuntu Regular, the same family one weight up, goes
        // first; Ubuntu Light stays behind it, and code keeps its fixed-width face.
        let fonts = definitions_with(None);
        assert!(fonts.font_data.contains_key(INTERFACE_NAME), "the face is registered");
        let proportional = fonts.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default();
        assert_eq!(proportional.first().map(String::as_str), Some(INTERFACE_NAME), "it is the first proportional face");
        assert_eq!(proportional.get(1).map(String::as_str), Some("Ubuntu-Light"), "egui's face stays just behind it");
        let monospace = fonts.families.get(&egui::FontFamily::Monospace).cloned().unwrap_or_default();
        assert!(!monospace.iter().any(|n| n == INTERFACE_NAME), "code keeps its fixed-width face");

        // The point of the same family: a line is exactly as tall as before, so nothing in the
        // window moves. Only the strokes are heavier.
        let row_height = |fonts: egui::FontDefinitions| {
            let ctx = egui::Context::default();
            ctx.set_fonts(fonts);
            let mut height = 0.0;
            let output = ctx.run_ui(egui::RawInput::default(), |ui| {
                height = ui.fonts_mut(|f| f.row_height(&egui::FontId::proportional(13.0)));
            });
            output.drop_without_applying_deltas();
            height
        };
        assert_eq!(row_height(definitions_with(None)), row_height(egui::FontDefinitions::default()), "the line height is unchanged");
    }

    #[test]
    fn the_hebrew_fallback_uses_regular_weight_without_changing_other_faces() {
        let fonts = definitions_with(None);
        let expected = egui::epaint::text::VariationCoords::new([(b"wght", 400.0)]);
        for (name, bytes) in BUNDLED {
            let face = fonts.font_data.get(name).expect("bundled face");
            assert_eq!(face.bytes(), bytes, "font bytes are unchanged");
            if name == "noto-sans-hebrew" {
                assert_eq!(face.tweak.coords, expected, "Hebrew should not render at the variable face's Thin default");
            } else {
                assert_eq!(face.tweak, egui::epaint::text::FontTweak::default(), "other scripts are unchanged");
            }
        }
    }

    #[test]
    fn a_chinese_interface_face_goes_just_before_the_bundled_cjk_face() {
        // Issue #788. Real font bytes stand in for Microsoft YaHei, which only Windows has.
        let fonts = definitions_with(Some(notecraft_text::fonts::CJK.to_vec()));
        assert!(fonts.font_data.contains_key(CHINESE_UI_NAME));
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            let list = fonts.families.get(&family).cloned().unwrap_or_default();
            let ours = list.iter().position(|n| n == CHINESE_UI_NAME).expect("the Chinese face is in the list");
            assert_eq!(list.get(ours + 1).map(String::as_str), Some("noto-sans-cjk-sc"), "{family:?}: it falls through to the bundled CJK face");
            assert!(list.iter().position(|n| n == "noto-sans-devanagari") < Some(ours), "{family:?}: the other scripts keep their place");
        }
        let plain = definitions_with(None);
        assert!(!plain.font_data.contains_key(CHINESE_UI_NAME));
        assert!(!plain.families.values().flatten().any(|n| n == CHINESE_UI_NAME));
    }

    #[test]
    fn a_japanese_interface_face_goes_just_before_the_bundled_cjk_face() {
        // Issue #1072. Real font bytes stand in for BIZ UDPGothic, which only some systems ship.
        let fonts = definitions_with_named(Some(egui::FontData::from_owned(notecraft_text::fonts::CJK.to_vec())), JAPANESE_UI_NAME);
        assert!(fonts.font_data.contains_key(JAPANESE_UI_NAME));
        assert!(!fonts.font_data.contains_key(CHINESE_UI_NAME));
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            let list = fonts.families.get(&family).cloned().unwrap_or_default();
            let ours = list.iter().position(|n| n == JAPANESE_UI_NAME).expect("the Japanese face is in the list");
            assert_eq!(list.get(ours + 1).map(String::as_str), Some("noto-sans-cjk-sc"), "{family:?}: it falls through to the bundled CJK face");
        }
    }

    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn the_japanese_candidates_name_the_shipped_files_and_faces() {
        // Issue #1072 review: Windows ships BIZ UDPGothic as the second face of
        // BIZ-UDGothicR.ttc, and Debian/Ubuntu keep NotoSansCJK-Regular.ttc under
        // opentype/noto. A readable but unusable candidate is rejected, so the next
        // candidate or the bundled face is used instead.
        assert_eq!(WINDOWS_JAPANESE_CANDIDATES[0], ("BIZ-UDGothicR.ttc", 1));
        assert!(LINUX_JAPANESE_DIRS.contains(&"/usr/share/fonts/opentype/noto"));
        assert!(LINUX_JAPANESE_CANDIDATES.contains(&("NotoSansCJK-Regular.ttc", 0)));
        assert!(usable_japanese_face(b"not a font".to_vec(), 0).is_none());
        assert!(usable_japanese_face(notecraft_text::fonts::CJK.to_vec(), 9).is_none(), "a face the file does not hold is rejected");
        let face = usable_japanese_face(notecraft_text::fonts::CJK.to_vec(), 0).expect("the bundled CJK face parses and draws kana");
        assert_eq!(face.index, 0);
    }

    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
    #[test]
    fn reinstalling_the_interface_faces_keeps_loaded_page_fonts() {
        // Issue #1072 review: switching the interface language reinstalls the faces, and a
        // page font loaded before the switch must stay registered with the new fallbacks.
        // Installing before the first frame must work too: printing does that.
        let family = "Test Page Face 1072".to_owned();
        let name = format!("notecraft-system-font:{family}");
        with_loads(|loads| {
            loads.loaded.insert(family.clone(), Ok(Arc::new(egui::FontData::from_static(notecraft_text::fonts::CJK))));
        });
        let ctx = egui::Context::default();
        ctx.data_mut(|data| {
            data.insert_temp(egui::Id::new("notecraft-page-font-results"), std::collections::BTreeMap::from([(family.clone(), true)]));
        });
        install(&ctx);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let fonts = ui.ctx().fonts(|fonts| fonts.definitions().clone());
            let chain = fonts.families.get(&named_family(&family)).expect("the page family survives the reinstall");
            assert_eq!(chain.first(), Some(&name));
            assert!(fonts.font_data.contains_key(&name), "the page face bytes survive");
            let proportional = fonts.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default();
            assert_eq!(&chain[1..], proportional.as_slice(), "the page family takes the new fallback chain");
        });
        out.textures_delta.clear();
        with_loads(|loads| loads.loaded.remove(&family));
    }

    #[test]
    fn switching_the_interface_to_chinese_installs_the_faces_again() {
        let ctx = egui::Context::default();
        crate::i18n::set_current("en");
        install_once(&ctx);
        assert_eq!(installed_for_cjk(&ctx), Some(None));
        crate::i18n::set_current("zh");
        install_once(&ctx);
        assert_eq!(
            installed_for_cjk(&ctx),
            Some(if cfg!(target_arch = "wasm32") { None } else { Some("zh") }),
            "only native installations follow the interface language"
        );
        // Issue #1072: Japanese gets its own system face, not the Chinese one.
        crate::i18n::set_current("ja");
        install_once(&ctx);
        assert_eq!(installed_for_cjk(&ctx), Some(if cfg!(target_arch = "wasm32") { None } else { Some("ja") }));
        crate::i18n::set_current("en");
        install_once(&ctx);
        assert_eq!(installed_for_cjk(&ctx), Some(None));
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear();
    }

    #[test]
    fn a_context_with_them_has_the_glyphs_and_one_without_does_not() {
        // One word per script: Arabic, Persian, Urdu, Hebrew, Hindi, Georgian, Chinese, Japanese, Korean.
        const WORDS: [&str; 9] = ["مرحبا", "سلام", "خوش آمدید", "שלום", "नमस्ते", "გამარჯობა", "你好", "こんにちは", "안녕하세요"];
        let plain = egui::Context::default();
        let mut out = plain.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear();
        let has = |ctx: &egui::Context, s: &str| ctx.fonts_mut(|f| f.has_glyphs(&egui::FontId::proportional(14.0), s));
        assert!(has(&plain, "Hello"));
        for w in WORDS {
            assert!(!has(&plain, w), "egui's own faces have no glyphs for {w}; that is why this crate adds some");
        }

        let ctx = egui::Context::default();
        assert!(!installed(&ctx));
        install_once(&ctx);
        install_once(&ctx);
        assert!(installed(&ctx));
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear();
        for w in WORDS {
            assert!(has(&ctx, w), "{w} should draw, not box");
        }
        assert!(has(&ctx, "Hello"), "Latin must still come from egui's own face");
        assert!(has(&ctx, "\u{1F600}"), "the bundled emoji face draws the emoji on every platform");
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
/// Nothing to rescan where installed fonts cannot be read.
pub fn rescan_in_background(_ctx: egui::Context) {}

#[cfg(test)]
mod emoji_fallback_tests {
    /// The block header's emoji choices must draw in the app, not panic or box. The
    /// bundled Twemoji face is the fallback where the system has none.
    #[test]
    fn the_block_emoji_choices_have_glyphs_once_the_fonts_are_installed() {
        let ctx = egui::Context::default();
        super::install_once(&ctx);
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear();
        for choice in crate::block_emoji::CHOICES {
            assert!(ctx.fonts_mut(|f| f.has_glyphs(&egui::FontId::proportional(14.0), choice)), "{choice} should draw, not box");
        }
    }
}
