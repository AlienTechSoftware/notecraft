//! Plain text search across the pages of a notebooks folder.

use crate::tree::{page_file, read_node, whole_listing};
use crate::{authors, spoken};
use notecraft_formats::{boxes, frontmatter, html, render};
use notecraft_model::PageFormat;
use notecraft_search::{PageIndex, PageTerms};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub path: PathBuf,
    pub title: String,
    pub snippet: String,
}

/// Pages whose title or text contains `needle` (ignoring case). At most `limit` hits.
pub fn search(root: &Path, needle: &str, limit: usize) -> Vec<Hit> {
    search_in(root, &[], needle, limit)
}

/// [`search`] over the notebooks folder and the notebooks opened from elsewhere, each of which
/// is a notebook folder in its own right. Searched as one: a page is found once however it is
/// reached, and `limit` is for all of them together (issue #127).
pub fn search_in(root: &Path, elsewhere: &[PathBuf], needle: &str, limit: usize) -> Vec<Hit> {
    let needle = needle.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    if needle.is_empty() || limit == 0 {
        return Vec::new();
    }
    let mut cache = cache();
    let forest = Scan::new(&cache).roots(root, elsewhere);
    let pages = flatten(&forest, true);
    cache.remember(&pages);
    pages
        .iter()
        .filter_map(|page| {
            let text = page.plain.as_deref()?;
            let pos = text.find(&needle)?;
            let from = text[..pos].char_indices().rev().nth(29).map_or(0, |(i, _)| i);
            let snippet: String = text[from..].chars().take(100).collect();
            Some(Hit { path: page.path.clone(), title: page.title.clone(), snippet: snippet.split_whitespace().collect::<Vec<_>>().join(" ") })
        })
        .take(limit)
        .collect()
}

/// Where a ranked text came from inside a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The page's own text (and title).
    Page,
    /// Alt text, read from the `alt` of the picture in the page markup.
    Alt,
    /// Text read from a picture by OCR (`<picture>.ocr.json`).
    Picture,
    /// Text read from the page's handwriting (issue #549): an ink file's `assets/<ink>.ocr.json`,
    /// whose boxes are in page points.
    Handwriting,
}

/// A box in picture pixels: four corners, top left first, clockwise.
pub type Quad = [[f32; 2]; 4];

/// One page found by the ranked search, with the best of its texts. For a hit on a picture's
/// text, `picture` is the picture and `boxes` are the boxes of the lines that match the query, in
/// its pixels. For a hit on handwriting, `picture` is the ink file and `boxes` are in page points.
#[derive(Clone, Debug, PartialEq)]
pub struct Ranked {
    pub path: PathBuf,
    pub title: String,
    pub source: Source,
    pub snippet: String,
    pub score: f64,
    pub picture: Option<PathBuf>,
    pub boxes: Vec<Quad>,
    /// The specific drawing these handwriting boxes came from.
    pub ink_fingerprint: Option<String>,
}

/// A text unit of one page, kept beside its index entry.
struct Piece {
    source: Source,
    text: String,
    /// For picture text: the picture and its lines with their boxes (from the `.ocr.json` file).
    picture: Option<PathBuf>,
    lines: Vec<(String, Quad)>,
    ink_fingerprint: Option<String>,
}

struct OcrReading {
    text: String,
    lines: Vec<(String, Quad)>,
    /// The hash of the file it was read from.
    fingerprint: String,
}

/// Reads OCR text and line polygons, when they were read from the file `of` (a picture or a
/// drawing) as it is now. An error only when `of` could not be read to tell.
fn read_ocr_json(path: &Path, of: &Path) -> std::io::Result<Option<OcrReading>> {
    let text = fs::read_to_string(path)?;
    let Some(reading) = parse_ocr_json(&text) else { return Ok(None) };
    // Do not index a replaced picture or edited handwriting from an older OCR snapshot. This hash
    // is checked when rebuilding the page's cached search text, not on every keystroke.
    let current = crate::fingerprint::of_file_now(of)?;
    Ok((reading.fingerprint == current).then_some(reading))
}

/// An OCR file's text and line polygons, whatever the file it was read from is now.
fn parse_ocr_json(text: &str) -> Option<OcrReading> {
    let value: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    if value.get("schema")?.as_str()? != "notecraft.ocr" || value.get("version")?.as_u64()? != 1 {
        return None;
    }
    let fingerprint = value.get("picture")?.get("sha256")?.as_str()?.to_owned();
    let mut lines = Vec::new();
    for item in value.get("lines")?.as_array()? {
        // A line without a polygon, four finite corners or text is skipped; the rest of the file still counts.
        let Some(polygon) = item.get("polygon").and_then(|p| p.as_array()) else { continue };
        let corners: Option<Vec<[f32; 2]>> = polygon
            .iter()
            .map(|c| {
                let xy = c.as_array()?;
                let (x, y) = (xy.first()?.as_f64()? as f32, xy.get(1)?.as_f64()? as f32);
                (x.is_finite() && y.is_finite()).then_some([x, y])
            })
            .collect();
        let Some(corners) = corners.filter(|c| c.len() == 4) else { continue };
        let quad = [corners[0], corners[1], corners[2], corners[3]];
        let Some(line_text) = item.get("text").and_then(|t| t.as_str()) else { continue };
        lines.push((line_text.to_string(), quad));
    }
    let text = value.get("text")?.as_str()?.to_string();
    Some(OcrReading { text, lines, fingerprint })
}

fn add_readings(dir: &Path, names: &[PathBuf], out: &mut Vec<Piece>) -> bool {
    if !names.iter().any(|p| p.to_str().is_some_and(|n| n.ends_with(".ocr.json"))) {
        return true;
    }
    let assets = dir.join("assets");
    let mut checked = true;
    // The text read from the page's handwriting is kept in assets too, named after its ink file.
    let inks = crate::page::ink_files(dir);
    for file in names {
        let Some(name) = file.file_name().and_then(|n| n.to_str()).map(str::to_string) else { continue };
        let Some(picture) = name.strip_suffix(".ocr.json") else { continue };
        // Root ink and an SVG attachment may have the same basename. An SVG companion is
        // only produced for a drawing: do not fall back to an attachment when its ink is gone.
        let (source, of) = if inks.iter().any(|ink| ink == picture) {
            (Source::Handwriting, dir.join(picture))
        } else if !picture.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("svg")) && assets.join(picture).is_file() {
            (Source::Picture, assets.join(picture))
        } else {
            continue;
        };
        let reading = read_ocr_json(file, &of).unwrap_or_else(|e| {
            log::debug!("the text of {name} was left out of the search: {e}");
            checked = false;
            None
        });
        if let Some(OcrReading { text, lines, fingerprint }) = reading {
            let ink_fingerprint = (source == Source::Handwriting).then_some(fingerprint);
            out.push(Piece { source, text, picture: Some(of), lines, ink_fingerprint });
        }
    }
    checked
}

/// A second write can have the same length and time on a coarse file system.
pub(crate) const SETTLE: std::time::Duration = std::time::Duration::from_secs(3);

#[derive(Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    bytes: u64,
    modified: SystemTime,
    // Sync tools can replace a file and preserve its old modification time.
    #[cfg(unix)]
    inode: u64,
    // An in-place sync can even preserve the inode. Setting mtime changes ctime.
    #[cfg(unix)]
    changed: (i64, i64),
}

#[cfg(not(target_arch = "wasm32"))]
fn file_stamp(meta: &fs::Metadata) -> Option<FileStamp> {
    let modified = meta.modified().ok()?;
    if SystemTime::now().duration_since(modified).ok()? < SETTLE {
        return None;
    }
    Some(FileStamp {
        bytes: meta.len(),
        modified,
        #[cfg(unix)]
        inode: std::os::unix::fs::MetadataExt::ino(meta),
        #[cfg(unix)]
        changed: (std::os::unix::fs::MetadataExt::ctime(meta), std::os::unix::fs::MetadataExt::ctime_nsec(meta)),
    })
}

#[cfg(target_arch = "wasm32")]
fn file_stamp(_: &fs::Metadata) -> Option<FileStamp> {
    None
}

#[derive(PartialEq, Eq)]
struct Stamp {
    format: PageFormat,
    main: FileStamp,
    other: Vec<(PathBuf, FileStamp)>,
}

fn listing(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    whole_listing(|| fs::read_dir(dir)?.map(|e| e.map(|e| e.path())).collect())
}

/// Everything derived from one read. Only the candidate tag lines survive parsing,
/// so a change to the custom tag list does not invalidate the notebook.
pub(crate) struct Facts {
    id: usize,
    pub path: PathBuf,
    real: PathBuf,
    stamp: Option<Stamp>,
    order: u32,
    pub title: String,
    plain: Option<String>,
    pieces: Vec<Piece>,
    pub tags: Vec<(usize, String, Option<bool>)>,
    pub clips: Vec<(spoken::Clip, Vec<String>)>,
    pub unindexed: Vec<spoken::Unindexed>,
    authors: authors::Authors,
}

fn next_id() -> usize {
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl Facts {
    fn read(path: &Path, real: PathBuf, format: PageFormat, file: &Path, stamp: Option<Stamp>, assets: &[PathBuf]) -> Self {
        let mut page = Self {
            id: next_id(),
            path: path.to_owned(),
            real,
            stamp,
            order: 0,
            title: String::new(),
            plain: None,
            pieces: Vec::new(),
            tags: Vec::new(),
            clips: Vec::new(),
            unindexed: Vec::new(),
            authors: Default::default(),
        };
        let text = fs::metadata(file).ok().filter(|m| m.len() <= crate::page::MAX_PAGE_BYTES as u64).and_then(|_| fs::read_to_string(file).ok());
        if let Some(text) = text {
            page.parse(format, &text, assets);
        } else {
            page.stamp = None;
            if let Some(info) = read_node(path) {
                page.title = info.title;
                page.order = info.order;
            }
        }
        if !add_readings(path, assets, &mut page.pieces) {
            page.stamp = None;
        }
        page
    }

    fn parse(&mut self, format: PageFormat, text: &str, assets: &[PathBuf]) {
        let (body, order) = match format {
            PageFormat::Html => (html::inner(text), html::meta(html::head(text), "notecraft:order")),
            PageFormat::Cmgfm => {
                let (head, body) = frontmatter::split_front(text);
                (body.trim_start_matches('\n').to_string(), frontmatter::value(&head, "order"))
            }
        };
        self.order = order.and_then(|v| v.parse().ok()).unwrap_or(0);
        self.title = crate::tree::raw_title(format, text).unwrap_or_else(|| crate::tree::UNTITLED_PAGE.to_string());
        self.authors = authors::read(format, text);
        let blocks = boxes::read(format, &body).0;
        let visible = match format {
            PageFormat::Html => html::strip_tags(&body),
            PageFormat::Cmgfm => html::strip_tags(&render::blocks_to_html(&blocks)),
        };
        let flat = visible.split_whitespace().collect::<Vec<_>>().join(" ");
        self.plain = Some(format!("{} {flat}", self.title).to_lowercase());
        self.pieces.push(Piece {
            source: Source::Page,
            text: format!("{} {visible}", self.title),
            picture: None,
            lines: Vec::new(),
            ink_fingerprint: None,
        });
        for (_, text) in crate::assets::alt_texts(&body, format) {
            self.pieces.push(Piece { source: Source::Alt, text, picture: None, lines: Vec::new(), ink_fingerprint: None });
        }
        self.tags = blocks.iter().enumerate().filter_map(|(i, b)| crate::tags::candidate(b).map(|(line, task)| (i, line, task))).collect();
        let (clips, unindexed) = spoken::from_blocks(&self.path, &self.title, &blocks, assets);
        self.clips = clips
            .into_iter()
            .map(|clip| {
                let words = notecraft_search::tokenize(&clip.text);
                (clip, words)
            })
            .collect();
        self.unindexed = unindexed;
    }

    fn bytes(&self) -> usize {
        let mut bytes = size_of::<Self>()
            + 128
            + self.path.as_os_str().len()
            + self.real.as_os_str().len()
            + self.title.capacity()
            + self.plain.as_ref().map_or(0, String::capacity)
            + author_bytes(&self.authors);
        if let Some(stamp) = &self.stamp {
            bytes += stamp.other.capacity() * size_of::<(PathBuf, FileStamp)>();
            for (path, _) in &stamp.other {
                bytes += path.as_os_str().len();
            }
        }
        bytes += self.pieces.capacity() * size_of::<Piece>();
        for piece in &self.pieces {
            bytes += piece.text.capacity()
                + piece.picture.as_ref().map_or(0, |p| p.as_os_str().len())
                + piece.ink_fingerprint.as_ref().map_or(0, String::capacity)
                + piece.lines.capacity() * size_of::<(String, Quad)>()
                + piece.lines.iter().map(|(s, _)| s.capacity()).sum::<usize>();
        }
        bytes += self.tags.capacity() * size_of::<(usize, String, Option<bool>)>() + self.tags.iter().map(|(_, s, _)| s.capacity()).sum::<usize>();
        bytes += self.clips.capacity() * size_of::<(spoken::Clip, Vec<String>)>() + self.unindexed.capacity() * size_of::<spoken::Unindexed>();
        for (clip, words) in &self.clips {
            bytes += clip.page.as_os_str().len()
                + clip.title.capacity()
                + clip.recording.capacity()
                + clip.text.capacity()
                + words.capacity() * size_of::<String>()
                + words.iter().map(String::capacity).sum::<usize>();
        }
        for clip in &self.unindexed {
            bytes += clip.page.as_os_str().len() + clip.title.capacity() + clip.recording.capacity();
        }
        bytes
    }
}

fn author_bytes(names: &authors::Authors) -> usize {
    names.names.capacity() * size_of::<String>()
        + names.names.iter().map(String::capacity).sum::<usize>()
        + names.last.as_ref().map_or(0, String::capacity)
}

fn resolved(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

struct Branch {
    path: PathBuf,
    target: Option<PathBuf>,
    order: u32,
    page: Option<Arc<Facts>>,
    children: Vec<Branch>,
    retry: bool,
}

impl Branch {
    fn sort(&mut self) {
        self.children.sort_by(|a, b| {
            a.order
                .cmp(&b.order)
                .then_with(|| a.path.file_name().unwrap_or_default().to_string_lossy().cmp(&b.path.file_name().unwrap_or_default().to_string_lossy()))
        });
    }

    fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.path.as_os_str().len()
            + self.target.as_ref().map_or(0, |p| p.as_os_str().len())
            + self.children.iter().map(Self::bytes).sum::<usize>()
            + self.page.as_ref().map_or(0, |p| p.bytes() + 64)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Scope {
    Container,
    Subtree,
    OnlyPage,
}

struct Scan<'a> {
    cache: &'a Cache,
    checked: AtomicUsize,
    changed: HashSet<PathBuf>,
}

impl<'a> Scan<'a> {
    fn new(cache: &'a Cache) -> Self {
        Self { cache, checked: AtomicUsize::new(0), changed: HashSet::new() }
    }

    fn branch(&self, dir: &Path, scope: Scope) -> Branch {
        self.visit(dir, &resolved(dir), scope, None)
    }

    fn dirty(&self, path: &Path, real: &Path) -> bool {
        self.changed.contains(path) || self.changed.contains(real)
    }

    // Resolve roots and links once. Ordinary children inherit the real parent.
    fn visit(&self, dir: &Path, real: &Path, scope: Scope, previous: Option<&mut Branch>) -> Branch {
        let target = (dir != real).then(|| real.to_owned());
        let mut branch = Branch { path: dir.to_owned(), target, order: 0, page: None, children: Vec::new(), retry: false };
        let paths = listing(dir).unwrap_or_else(|_| {
            branch.retry = true;
            Vec::new()
        });
        let mut files = Vec::new();
        let mut children = Vec::new();
        let mut assets = Vec::new();
        for path in paths {
            let Ok(mut meta) = fs::symlink_metadata(&path) else {
                branch.retry = true;
                continue;
            };
            let linked = meta.file_type().is_symlink();
            if linked {
                let Ok(target) = fs::metadata(&path) else {
                    branch.retry = true;
                    continue;
                };
                meta = target;
            }
            if meta.is_file() {
                files.push((path, meta));
            } else if meta.is_dir() {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                if name == "assets" {
                    assets = listing(&path).unwrap_or_else(|_| {
                        branch.retry = true;
                        Vec::new()
                    });
                    assets.sort();
                } else if !name.starts_with('.') {
                    let target = if linked {
                        let target = resolved(&path);
                        if real.starts_with(&target) {
                            continue;
                        }
                        target
                    } else {
                        real.join(path.file_name().unwrap_or_default())
                    };
                    children.push((path, target));
                }
            }
        }
        let main = PageFormat::ALL
            .iter()
            .find_map(|format| files.iter().find(|(p, _)| p.file_name().is_some_and(|n| n == format.file_name())).map(|(p, m)| (*format, p, m)));
        if let Some((format, file, meta)) = main.filter(|_| scope != Scope::Container) {
            self.checked.fetch_add(1, Ordering::Relaxed);
            let stamp = if branch.retry {
                None
            } else {
                file_stamp(meta).and_then(|main| {
                    let mut other = Vec::new();
                    for (path, m) in &files {
                        if path != file {
                            other.push((path.clone(), file_stamp(m)?));
                        }
                    }
                    for path in &assets {
                        let m = fs::metadata(path).ok()?;
                        if m.is_file() {
                            other.push((path.clone(), file_stamp(&m)?));
                        }
                    }
                    other.sort_by(|a, b| a.0.cmp(&b.0));
                    Some(Stamp { format, main, other })
                })
            };
            let page = match self.cache.pages.get(dir) {
                Some(page) if !self.dirty(dir, real) && stamp.is_some() && page.stamp == stamp && page.real == real => Arc::clone(page),
                _ => Arc::new(Facts::read(dir, real.to_owned(), format, file, stamp, &assets)),
            };
            branch.order = page.order;
            branch.retry |= page.stamp.is_none();
            branch.page = Some(page);
            if scope == Scope::OnlyPage {
                return branch;
            }
        } else if scope != Scope::Container
            && let Some(info) = read_node(dir)
        {
            branch.order = info.order;
            if info.protected == Some(crate::protect::State::Locked) {
                return branch;
            }
        }
        // A fresh parent does not make its children fresh. Keep the old
        // branches if the listing still names the same subpages and targets.
        if let Some(old) = previous
            && branch.page.is_some()
            && old.children.len() == children.len()
        {
            let listed: HashMap<_, _> = children.iter().map(|(p, t)| (p, t)).collect();
            if old.children.iter().all(|child| listed.get(&child.path).copied() == Some(child.real())) {
                branch.children = std::mem::take(&mut old.children);
                branch.refresh_children(self);
                return branch;
            }
        }
        branch.children = children.par_iter().map(|(path, target)| self.visit(path, target, Scope::Subtree, None)).collect();
        branch.sort();
        branch
    }

    fn roots(&self, root: &Path, elsewhere: &[PathBuf]) -> Vec<Branch> {
        let mut forest = vec![self.branch(root, Scope::Container)];
        forest.extend(elsewhere.iter().map(|p| self.branch(p, Scope::Subtree)));
        forest
    }
}

fn flatten(forest: &[Branch], unique: bool) -> Vec<Arc<Facts>> {
    fn visit<'a>(node: &'a Branch, pages: &mut Vec<Arc<Facts>>, seen: &mut Option<HashSet<&'a Path>>) {
        if let Some(page) = &node.page
            && seen.as_mut().is_none_or(|s| s.insert(&page.real))
        {
            pages.push(Arc::clone(page));
        }
        for child in &node.children {
            visit(child, pages, seen);
        }
    }
    let mut pages = Vec::new();
    let mut seen = unique.then(HashSet::new);
    for node in forest {
        visit(node, &mut pages, &mut seen);
    }
    pages
}

pub(crate) fn with_pages<T>(scopes: &[PathBuf], only_page: bool, unique: bool, use_pages: impl FnOnce(&[Arc<Facts>]) -> T) -> T {
    let mut cache = cache();
    let scan = Scan::new(&cache);
    let scope = if only_page { Scope::OnlyPage } else { Scope::Subtree };
    let forest: Vec<_> = scopes.par_iter().map(|dir| scan.branch(dir, scope)).collect();
    let pages = flatten(&forest, unique);
    cache.remember(&pages);
    use_pages(&pages)
}

// Charge the allocation sizes we retain, including text, line data and index
// postings. The current request can be larger. It is answered in full and then
// released. Overlapping scopes are charged separately, even for shared pages.
const MAX_BYTES: usize = 512 * 1024 * 1024;
const MAX_PAGES: usize = 120_000;
const KEPT_INDEXES: usize = 4;

struct Names {
    real: PathBuf,
    format: PageFormat,
    stamp: FileStamp,
    authors: authors::Authors,
}

#[derive(Default)]
struct Cache {
    pages: HashMap<PathBuf, Arc<Facts>>,
    names: HashMap<PathBuf, Names>,
    built: VecDeque<Built>,
    bytes: usize,
}

impl Cache {
    fn remember(&mut self, pages: &[Arc<Facts>]) {
        for page in pages {
            if let Some(names) = self.names.remove(&page.path) {
                self.bytes -= names.bytes(&page.path);
            }
            if self.pages.get(&page.path).is_some_and(|old| old.id == page.id) {
                continue;
            }
            if let Some(old) = self.pages.remove(&page.path) {
                self.bytes -= old.bytes();
            }
            if page.stamp.is_some() {
                self.bytes += page.bytes();
                self.pages.insert(page.path.clone(), Arc::clone(page));
            }
        }
        self.trim();
    }

    fn trim(&mut self) {
        if self.pages.len() + self.names.len() > MAX_PAGES || self.bytes > MAX_BYTES {
            self.pages = HashMap::new();
            self.names = HashMap::new();
            self.bytes = 0;
        }
        while self.built.len() > KEPT_INDEXES || self.bytes + self.built.iter().map(|b| b.bytes).sum::<usize>() > MAX_BYTES {
            let Some(index) = self.built.iter().rposition(|b| b.key.feed == 0).or_else(|| self.built.len().checked_sub(1)) else { break };
            self.built.remove(index);
        }
    }
}

// Serialize refresh and eviction. Workers only borrow the old snapshot. In
// particular, no worker can put a section back after forget_under returns.
fn cache() -> std::sync::MutexGuard<'static, Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    let lock = CACHE.get_or_init(Mutex::default);
    lock.lock().unwrap_or_else(|poisoned| {
        let mut guard = poisoned.into_inner();
        *guard = Cache::default();
        lock.clear_poison();
        guard
    })
}

impl Names {
    fn bytes(&self, path: &Path) -> usize {
        size_of::<Self>() + 64 + path.as_os_str().len() + self.real.as_os_str().len() + author_bytes(&self.authors)
    }
}

/// Author-only requests need only the main file. Do not open assets or render
/// page bodies to build the list, even when search has not run yet.
pub(crate) fn page_authors<'a>(dirs: impl Iterator<Item = &'a Path>) -> Vec<authors::Authors> {
    let dirs: Vec<_> = dirs.collect();
    let mut cache = cache();
    let results: Vec<_> = dirs
        .par_iter()
        .map(|&dir| {
            let Some((format, path)) = page_file(dir) else { return (authors::Authors::default(), None) };
            let stamp = fs::metadata(&path).ok().and_then(|m| file_stamp(&m));
            if let Some(stamp) = stamp {
                if let Some(page) = cache.pages.get(dir)
                    && page.stamp.as_ref().is_some_and(|s| s.format == format && s.main == stamp)
                {
                    return (page.authors.clone(), None);
                }
                if let Some(names) = cache.names.get(dir)
                    && (names.format, names.stamp) == (format, stamp)
                {
                    return (names.authors.clone(), None);
                }
            }
            let Ok(text) = fs::read_to_string(&path) else { return (authors::Authors::default(), None) };
            let authors = authors::read(format, &text);
            let keep = stamp.map(|stamp| Names { real: resolved(dir), format, stamp, authors: authors.clone() });
            (authors, keep)
        })
        .collect();
    let mut out = Vec::with_capacity(dirs.len());
    for (dir, (authors, keep)) in dirs.into_iter().zip(results) {
        if let Some(names) = keep {
            cache.bytes += names.bytes(dir);
            if let Some(old) = cache.names.insert(dir.to_owned(), names) {
                cache.bytes -= old.bytes(dir);
            }
        }
        out.push(authors);
    }
    cache.trim();
    out
}

/// Drop every copy, including an index built through a notebook link.
pub fn forget_under(dir: &Path) {
    let mut cache = cache();
    let real = resolved(dir);
    crate::fingerprint::forget_under(dir);
    crate::fingerprint::forget_under(&real);
    let under = |path: &Path, canonical: &Path| path.starts_with(dir) || canonical.starts_with(&real);
    cache.pages.retain(|path, p| !under(path, &p.real));
    cache.names.retain(|path, n| !under(path, &n.real));
    cache.built.retain(|b| !b.pages.iter().any(|p| under(&p.path, &p.real)));
    cache.bytes = cache.pages.values().map(|p| p.bytes()).sum::<usize>() + cache.names.iter().map(|(path, n)| n.bytes(path)).sum::<usize>();
}

#[derive(PartialEq, Eq)]
struct Key {
    root: PathBuf,
    elsewhere: Vec<PathBuf>,
    scoped: bool,
    feed: usize,
}

struct Built {
    key: Key,
    forest: Vec<Branch>,
    pages: Vec<Arc<Facts>>,
    order: HashMap<usize, usize>,
    index: PageIndex,
    bytes: usize,
    retry: bool,
}

impl Branch {
    fn needs_retry(&self) -> bool {
        self.retry || self.children.iter().any(Self::needs_retry)
    }

    fn real(&self) -> &PathBuf {
        self.target.as_ref().unwrap_or(&self.path)
    }

    fn refresh(&mut self, scan: &Scan<'_>, scope: Scope) {
        if self.retry || scan.dirty(&self.path, self.real()) {
            let dir = self.path.clone();
            *self = scan.visit(&dir, &resolved(&dir), scope, Some(self));
        } else {
            self.refresh_children(scan);
        }
    }

    fn refresh_children(&mut self, scan: &Scan<'_>) {
        self.children.par_iter_mut().for_each(|child| child.refresh(scan, Scope::Subtree));
        self.sort();
    }
}

impl Built {
    fn new(key: Key) -> Self {
        Self { key, forest: Vec::new(), pages: Vec::new(), order: HashMap::new(), index: PageIndex::default(), bytes: 0, retry: false }
    }

    fn update(&mut self, cache: &mut Cache, changed: &[PathBuf]) -> (usize, usize) {
        if self.key.feed != 0 && !self.forest.is_empty() && changed.is_empty() && !self.retry {
            return (0, 0);
        }
        let mut scan = Scan::new(cache);
        for dir in changed {
            let path = if dir.ends_with("assets") { dir.parent().unwrap_or(dir) } else { dir };
            scan.changed.insert(path.to_owned());
            scan.changed.insert(resolved(path));
        }
        if self.key.scoped {
            self.forest = vec![scan.branch(&self.key.root, Scope::OnlyPage)];
        } else if self.key.feed == 0 || self.forest.is_empty() {
            self.forest = scan.roots(&self.key.root, &self.key.elsewhere);
        } else {
            for (i, node) in self.forest.iter_mut().enumerate() {
                node.refresh(&scan, if i == 0 { Scope::Container } else { Scope::Subtree });
            }
        }
        let checked = scan.checked.load(Ordering::Relaxed);
        self.retry = self.forest.iter().any(Branch::needs_retry);
        let pages = flatten(&self.forest, true);
        if self.key.feed == 0 {
            self.forest = Vec::new();
            if pages.len() == self.pages.len() && pages.iter().zip(&self.pages).all(|(a, b)| a.id == b.id) {
                return (checked, 0);
            }
        }
        let order: HashMap<_, _> = pages.iter().enumerate().map(|(i, p)| (p.id, i)).collect();
        for old in &self.pages {
            if !order.contains_key(&old.id) {
                self.index.remove(old.id);
                if cache.pages.get(&old.path).is_some_and(|p| p.id == old.id) {
                    cache.pages.remove(&old.path);
                    cache.bytes -= old.bytes();
                }
            }
        }
        let changed_pages: Vec<_> = pages.iter().filter(|p| !self.order.contains_key(&p.id)).collect();
        let indexed = changed_pages.len();
        // Tokenize in bounded batches. Do not stage a second notebook of strings.
        for batch in changed_pages.chunks(256) {
            let additions: Vec<_> = batch.par_iter().map(|p| (p.id, PageTerms::new(p.pieces.iter().map(|piece| piece.text.as_str())))).collect();
            for (id, terms) in additions {
                self.index.replace(id, terms);
            }
        }
        cache.remember(&pages);
        self.order = order;
        self.pages = pages;
        let data = if self.forest.is_empty() {
            self.pages.iter().map(|p| p.bytes() + 64).sum::<usize>()
        } else {
            self.forest.iter().map(Branch::bytes).sum()
        };
        self.bytes = self.index.estimated_bytes() + data;
        (checked, indexed)
    }

    fn ranked_pages(&self, wanted: &[String], limit: usize) -> Vec<Ranked> {
        self.index
            .best(wanted, limit, |id| self.order[&id])
            .into_iter()
            .map(|(id, i, score)| {
                let page = &self.pages[self.order[&id]];
                let piece = &page.pieces[i];
                let boxes =
                    piece.lines.iter().filter(|(words, _)| notecraft_search::match_ranges(words, wanted).next().is_some()).map(|(_, q)| *q).collect();
                Ranked {
                    path: page.path.clone(),
                    title: page.title.clone(),
                    source: piece.source,
                    snippet: snippet_around(&piece.text, wanted),
                    score,
                    picture: piece.picture.clone(),
                    boxes,
                    ink_fingerprint: piece.ink_fingerprint.clone(),
                }
            })
            .collect()
    }
}

/// One caller's change feed. Only an opaque number and work counts live here.
/// Dropping a feed or starting another window never shares a dirty list.
#[derive(Default)]
pub struct Changes {
    id: usize,
    /// Pages checked on the last call.
    pub checked: usize,
    /// Pages added to the index on the last call.
    pub indexed: usize,
}

impl Drop for Changes {
    fn drop(&mut self) {
        if self.id != 0 {
            cache().built.retain(|b| b.key.feed != self.id);
        }
    }
}

impl Changes {
    /// Like [ranked], with a complete list of changed folders since the previous
    /// call. Pass an empty slice for no changes. Report each edited page or
    /// its assets folder, and the parent for additions, removals or moves.
    /// After missed events, report all roots including external notebooks.
    /// Fresh and unreadable pages are always retried.
    pub fn ranked(&mut self, root: &Path, elsewhere: &[PathBuf], query: &str, limit: usize, changed: &[PathBuf]) -> Vec<Ranked> {
        if self.id == 0 {
            self.id = next_id();
        }
        self.run(root, elsewhere, query, limit, false, changed)
    }

    fn run(&mut self, root: &Path, elsewhere: &[PathBuf], query: &str, limit: usize, scoped: bool, changed: &[PathBuf]) -> Vec<Ranked> {
        let mut wanted = notecraft_search::tokenize(query);
        wanted.sort();
        wanted.dedup();
        self.checked = 0;
        self.indexed = 0;
        if wanted.is_empty() || limit == 0 {
            if self.id != 0 {
                cache().built.retain(|b| b.key.feed != self.id);
            }
            return Vec::new();
        }
        let key = Key { root: root.to_owned(), elsewhere: elsewhere.to_vec(), scoped, feed: self.id };
        let mut cache = cache();
        if self.id != 0 {
            // A changed set of roots starts a new baseline for this caller.
            cache.built.retain(|b| b.key.feed != self.id || b.key == key);
        }
        let mut built = cache.built.iter().position(|b| b.key == key).and_then(|i| cache.built.remove(i)).unwrap_or_else(|| Built::new(key));
        (self.checked, self.indexed) = built.update(&mut cache, changed);
        let hits = built.ranked_pages(&wanted, limit);
        if built.pages.len() <= MAX_PAGES && built.bytes <= MAX_BYTES {
            cache.built.push_front(built);
        }
        cache.trim();
        hits
    }
}

/// Rank all open notebooks. Without a change feed every call checks disk.
pub fn ranked(root: &Path, elsewhere: &[PathBuf], query: &str, limit: usize) -> Vec<Ranked> {
    Changes::default().run(root, elsewhere, query, limit, false, &[])
}

/// Rank one page alone, or a whole section or notebook.
pub fn ranked_under(scope: &Path, query: &str, limit: usize) -> Vec<Ranked> {
    Changes::default().run(scope, &[], query, limit, true, &[])
}

/// Byte ranges of whole words in a displayed excerpt that match the query.
pub fn snippet_matches(snippet: &str, query: &str) -> Vec<std::ops::Range<usize>> {
    notecraft_search::match_ranges(snippet, &notecraft_search::tokenize(query)).collect()
}

/// A short, single-line snippet of `text`, lowercased as the search has always shown them, centred on
/// the first place a wanted word appears. With no match in view it starts at the top of the text.
fn snippet_around(text: &str, wanted: &[String]) -> String {
    const WIDTH: usize = 120;
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let first = notecraft_search::match_ranges(&flat, wanted).next().map_or(0, |range| range.start);
    let chars: Vec<char> = flat.chars().collect();
    let at = flat[..first].chars().count();
    let start = at.saturating_sub(WIDTH / 3).min(chars.len().saturating_sub(WIDTH));
    chars[start..(start + WIDTH).min(chars.len())].iter().collect()
}

#[cfg(test)]
mod tests {
    /// The bytes of the fixture's picture. Its OCR file carries their hash, as the OCR job writes it.
    const PICTURE: &[u8] = b"not really a picture";

    /// The OCR file a picture would have: its lines, each with a four-corner polygon `[x0,y0,...,y3]`.
    fn ocr_json_for(lines: &[(&str, serde_json::Value)]) -> String {
        let items: Vec<serde_json::Value> =
            lines.iter().map(|(text, polygon)| serde_json::json!({ "text": text, "polygon": polygon, "confidence": null })).collect();
        let joined: Vec<&str> = lines.iter().map(|(text, _)| *text).collect();
        serde_json::json!({
            "schema": "notecraft.ocr", "version": 1,
            "picture": { "name": "receipt.png", "sha256": sha256_of(PICTURE), "width": 0, "height": 0 },
            "produced": { "at": 0, "by": "test" },
            "text": joined.join("\n"), "lines": items, "bounds": null, "alt": null,
        })
        .to_string()
    }

    fn sha256_of(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        format!("{:x}", Sha256::digest(bytes))
    }

    fn corners(c: [f32; 8]) -> serde_json::Value {
        serde_json::json!([[c[0], c[1]], [c[2], c[3]], [c[4], c[5]], [c[6], c[7]]])
    }

    use super::*;
    use crate::ops;
    use crate::page::save_body;
    use crate::settings::Settings;
    use crate::testing::TempDir;
    use notecraft_model::NodeKind;

    fn fixture(t: &TempDir) -> PathBuf {
        let s = Settings::at(t.path().join("s.toml"));
        let root = t.path().join("nb");
        let nb = ops::create_notebook(&root, "NB", None, &s).expect("nb");
        let a = ops::create_node(&nb, "Kickoff", NodeKind::Page, Some(PageFormat::Html), &s).expect("a");
        save_body(&a, "<h1>Kickoff</h1><p>We decide the <b>format</b> today.</p>").expect("save");
        let b = ops::create_node(&a, "Minutes", NodeKind::Page, Some(PageFormat::Cmgfm), &s).expect("b");
        save_body(&b, "# Minutes\n\n- [ ] Review the caf\u{e9} budget\n").expect("save");
        root
    }

    // Reset access times so a single page read (including a header) is visible.
    #[cfg(target_os = "linux")]
    #[test]
    fn settled_pages_are_not_opened_again_by_search_or_lists() {
        let t = TempDir::new("search-work");
        let root = fixture(&t);
        age(&root, 60);
        let tree = crate::tree::load_notebooks(&root);
        let book = tree[0].path.clone();
        let parent = &tree[0].children[0];
        let files = [&parent.path, &parent.children[0].path].map(|p| page_file(p).expect("page").1);
        let reset = || {
            for path in &files {
                let times = std::fs::FileTimes::new().set_accessed(std::time::UNIX_EPOCH);
                std::fs::File::options().write(true).open(path).expect("file").set_times(times).expect("reset");
            }
        };
        let reads = || files.iter().filter(|p| p.metadata().expect("file").accessed().expect("time") != std::time::UNIX_EPOCH).count();
        reset();
        assert_eq!(search(&root, "budget", 20).len(), 1);
        if reads() == 0 {
            return; // A noatime mount cannot count reads.
        }
        assert_eq!(reads(), 2);
        reset();
        // Resetting atime also advances ctime. Record that change in the fixture
        // before measuring, or the reset itself looks like a sync edit.
        {
            let mut cache = cache();
            for path in &files {
                let entry = cache.pages.get_mut(path.parent().expect("page")).expect("settled page");
                let page = Arc::get_mut(entry).expect("only the substring cache");
                let stamp = page.stamp.as_mut().expect("stamp");
                stamp.main.changed = file_stamp(&path.metadata().expect("file")).expect("settled").changed;
            }
        }
        assert_eq!(ranked(&root, &[], "budget", 20).len(), 1);
        assert_eq!(reads(), 0, "ranking");
        assert_eq!(search_in(&root, &[], "budget", 20).len(), 1);
        assert_eq!(reads(), 0, "substring");
        assert_eq!(crate::tags::find(std::slice::from_ref(&book), false, 20).len(), 1);
        assert_eq!(reads(), 0, "tags");
        assert!(crate::spoken::search([book], "budget", 20).clips.is_empty());
        assert_eq!(reads(), 0, "transcripts");
        assert_eq!(crate::authors::pages(&tree).len(), 2);
        assert_eq!(reads(), 0, "authors");
        save_body(&parent.children[0].path, "bucket").expect("edit");
        let times = std::fs::FileTimes::new().set_accessed(std::time::UNIX_EPOCH);
        std::fs::File::options().write(true).open(&files[1]).expect("file").set_times(times).expect("reset");
        assert_eq!(ranked(&root, &[], "bucket", 20).len(), 1);
        assert_eq!(reads(), 1, "only the fresh page");
    }

    #[test]
    fn change_feed_checks_only_dirty_or_unsettled_pages() {
        let t = TempDir::new("search-change-feed");
        let root = fixture(&t);
        age(&root, 60);
        let mut feed = Changes::default();
        let hits = feed.ranked(&root, &[], "budget", 20, &[]);
        let page = &hits[0].path;
        assert_eq!((feed.checked, feed.indexed), (2, 2));
        assert_eq!(feed.ranked(&root, &[], "budget", 20, &[]), hits);
        assert_eq!((feed.checked, feed.indexed), (0, 0));
        save_body(page, "bucket").expect("save");
        // A second window's ordinary query must not consume this window's changes.
        let second = std::thread::scope(|scope| scope.spawn(|| ranked(&root, &[], "bucket", 20)).join().expect("second window"));
        assert_eq!(second.len(), 1);
        assert_eq!(feed.ranked(&root, &[], "bucket", 20, std::slice::from_ref(page)).len(), 1);
        assert_eq!((feed.checked, feed.indexed), (1, 1));
        assert_eq!(feed.ranked(&root, &[], "bucket", 20, &[]), second);
        save_body(page, "budget").expect("immediate edit");
        assert_eq!(feed.ranked(&root, &[], "budget", 20, &[]).len(), 1);
        assert_eq!((feed.checked, feed.indexed), (1, 1));
        forget_under(page);
        std::fs::remove_dir_all(page).expect("removed");
        assert!(feed.ranked(&root, &[], "budget", 20, &[]).is_empty());
    }

    #[test]
    fn refreshing_a_parent_page_leaves_its_settled_subpage_alone() {
        let t = TempDir::new("search-parent-change");
        let root = fixture(&t);
        age(&root, 60);
        let mut feed = Changes::default();
        let hits = feed.ranked(&root, &[], "budget", 10, &[]);
        let parent = hits[0].path.parent().expect("parent").to_owned();
        save_body(&parent, "<p>Revised</p>").expect("edit");
        assert_eq!(feed.ranked(&root, &[], "revised", 10, std::slice::from_ref(&parent)).len(), 1);
        assert_eq!((feed.checked, feed.indexed), (1, 1));
        assert_eq!(feed.ranked(&root, &[], "budget", 10, &[])[0].path, hits[0].path);
        assert_eq!((feed.checked, feed.indexed), (1, 1));
        let added = parent.join("added");
        fs::create_dir(&added).expect("folder");
        fs::write(added.join("index.md"), "budget").expect("page");
        assert_eq!(feed.ranked(&root, &[], "budget", 10, std::slice::from_ref(&parent)).len(), 2);
        fs::remove_dir_all(&added).expect("remove");
        assert_eq!(feed.ranked(&root, &[], "budget", 10, &[parent]).len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn sync_in_place_can_restore_an_old_time_and_size() {
        let t = TempDir::new("search-sync");
        let root = fixture(&t);
        age(&root, 60);
        let page = &ranked(&root, &[], "budget", 20)[0].path;
        let file = page_file(page).expect("file").1;
        let before = file_stamp(&file.metadata().expect("metadata")).expect("settled");
        let stamp = before.modified;
        let text = fs::read_to_string(&file).expect("read");
        fs::write(&file, text.replace("budget", "bucket")).expect("synced");
        fs::File::options().write(true).open(&file).expect("open").set_modified(stamp).expect("restore mtime");
        if before == file_stamp(&file.metadata().expect("metadata")).expect("settled") {
            return; // This mount has no finer change counter.
        }
        assert_eq!(ranked(&root, &[], "bucket", 20).len(), 1);
        assert_eq!(crate::tags::find(std::slice::from_ref(page), true, 20)[0].text, "Review the caf\u{e9} bucket");
    }

    #[cfg(unix)]
    #[test]
    fn forgetting_the_real_section_also_drops_linked_pages_and_authors() {
        let t = TempDir::new("search-linked");
        let root = fixture(&t);
        age(&root, 60);
        let linked = t.path().join("linked");
        fs::create_dir(&linked).expect("root");
        let book = root.join("nb");
        let alias = linked.join("alias");
        std::os::unix::fs::symlink(&book, &alias).expect("link");
        let tree = crate::tree::load_notebooks(&linked);
        assert_eq!(crate::authors::pages(&tree).len(), 2);
        assert!(cache().names.keys().any(|p| p.starts_with(&alias)));
        let mut feed = Changes::default();
        let hits = feed.ranked(&linked, std::slice::from_ref(&book), "budget", 10, &[]);
        assert_eq!(hits.len(), 1);
        let page = &hits[0].path;
        assert!(page.starts_with(&alias));
        assert_eq!(crate::authors::of(&book.join(page.strip_prefix(&alias).expect("page"))), authors::Authors::default());
        forget_under(&book);
        let cache = cache();
        assert!(!cache.names.keys().any(|p| p.starts_with(&book) || p.starts_with(&alias)));
        assert!(!cache.pages.contains_key(page));
        assert!(cache.built.iter().all(|b| b.key.feed != feed.id));
    }

    #[test]
    fn generated_notebook_preserves_ranked_results() {
        let t = TempDir::new("search-generated");
        let root = t.path().join("root");
        let nb = root.join("book");
        for i in 0..83 {
            let dir = nb.join(format!("page-{i}"));
            std::fs::create_dir_all(&dir).expect("folder");
            let word = if i % 3 == 0 { "jam" } else { "butter" };
            let body = "bread ".repeat(i % 5);
            let text = format!(
                r#"<html><head><title>Page {}</title></head><body><p>{body}</p><img src="assets/p.png" alt="{word} toast"></body></html>"#,
                i % 7,
            );
            std::fs::write(dir.join("index.html"), text).expect("page");
        }
        age(&root, 60);
        let mut feed = Changes::default();
        assert_eq!(feed.ranked(&root, &[], "toast", 20, &[]).len(), 20);
        {
            let cache = cache();
            let built = cache.built.iter().find(|b| b.key.feed == feed.id).expect("index");
            let facts = built.pages.iter().map(|p| p.bytes()).sum::<usize>();
            let bytes = built.bytes + facts;
            eprintln!(
                "{} pages, {} bytes of facts, {} index, {} charged with sharing",
                built.pages.len(),
                facts,
                built.index.estimated_bytes(),
                bytes
            );
            assert!(bytes / built.pages.len() < MAX_BYTES / 100_000);
        }
        for query in ["bread", "jam toast", "bread jam", "page bread toast", "butter", "1", "missing"] {
            let all = ranked(&root, &[], query, 100);
            for limit in [1, 7, 20, 100] {
                assert_eq!(ranked(&root, &[], query, limit), all[..limit.min(all.len())]);
            }
        }
    }

    #[test]
    fn finds_text_in_both_formats_and_in_titles() {
        let t = TempDir::new("search1");
        let root = fixture(&t);
        assert_eq!(search(&root, "decide the format", 10).len(), 1, "tags between words are ignored");
        assert_eq!(search(&root, "CAF\u{c9}", 10).len(), 1, "case-insensitive, non-ASCII");
        assert_eq!(search(&root, "minutes", 10).len(), 1, "title match");
        assert!(search(&root, "absent", 10).is_empty());
    }

    #[test]
    fn a_page_scope_excludes_subpages_and_highlights_normalized_words() {
        let t = TempDir::new("ranked-scope");
        let root = fixture(&t);
        let all = ranked(&root, &[], "budget", 1);
        assert_eq!(all.len(), 1);
        let parent = all[0].path.parent().expect("parent page");
        assert!(ranked_under(parent, "budget", 1).is_empty());
        let notebook = parent.parent().expect("notebook");
        assert_eq!(ranked_under(notebook, "budget", 1), all);

        let snippet = "cafeteria, cafe\u{301}, \u{645}\u{644}\u{641}";
        let matches = snippet_matches(snippet, "CAF\u{c9} \u{645}\u{644}\u{641}");
        assert_eq!(matches.into_iter().map(|range| &snippet[range]).collect::<Vec<_>>(), ["cafe\u{301}", "\u{645}\u{644}\u{641}"]);
    }

    /// Issue #104: on a CMGFM page a phrase is found whatever marks are round its words, as
    /// it is on an HTML page.
    #[test]
    fn a_phrase_across_formatting_is_found_on_a_markdown_page() {
        let t = TempDir::new("search-md-formatting");
        let s = Settings::at(t.path().join("s.toml"));
        let root = t.path().join("nb");
        let nb = ops::create_notebook(&root, "NB", None, &s).expect("nb");
        let md = ops::create_node(&nb, "Markdown", NodeKind::Page, Some(PageFormat::Cmgfm), &s).expect("md");
        save_body(&md, "Hello **world**, see the *new* [plan](https://example.test) and `the code`.\n").expect("save");
        let html = ops::create_node(&nb, "Html", NodeKind::Page, Some(PageFormat::Html), &s).expect("html");
        save_body(&html, "<p>Hello <b>world</b>, see the <i>new</i> <a href=\"https://example.test\">plan</a> and <code>the code</code>.</p>")
            .expect("save");
        for phrase in ["Hello world", "see the new plan and the code"] {
            let found: Vec<String> = search(&root, phrase, 10).into_iter().map(|hit| hit.title).collect();
            assert!(found.contains(&"Markdown".to_string()) && found.contains(&"Html".to_string()), "{phrase:?} on both pages: {found:?}");
        }
        assert!(search(&root, "**world**", 10).is_empty(), "the marks themselves are not words on the page");
    }

    #[test]
    fn limits_and_empty_needles() {
        let t = TempDir::new("search2");
        let root = fixture(&t);
        assert!(search(&root, "", 10).is_empty());
        assert!(search(&root, "   ", 10).is_empty());
        assert!(search(&root, "the", 0).is_empty());
        assert_eq!(search(&root, "the", 1).len(), 1);
    }

    #[test]
    fn snippets_are_short_single_lines() {
        let t = TempDir::new("search3");
        let root = fixture(&t);
        let hit = &search(&root, "review", 5)[0];
        assert!(hit.snippet.chars().count() <= 100 && !hit.snippet.contains('\n'), "{:?}", hit.snippet);
    }

    #[test]
    fn a_missing_root_is_empty_not_an_error() {
        assert!(search(Path::new("/definitely/not/here"), "x", 5).is_empty());
    }

    /// Issue #105: a word that is partly bold on an HTML page is found as the word it reads as.
    #[test]
    fn a_partly_formatted_word_on_an_html_page_is_found() {
        let t = TempDir::new("search-html-inline");
        let s = Settings::at(t.path().join("s.toml"));
        let root = t.path().join("nb");
        let nb = ops::create_notebook(&root, "NB", None, &s).expect("nb");
        let page = ops::create_node(&nb, "Plain", NodeKind::Page, Some(PageFormat::Html), &s).expect("page");
        save_body(&page, "<p>The for<b>mat</b> of co<i>op</i>eration</p>").expect("save");
        assert_eq!(search(&root, "format", 10).len(), 1);
        assert_eq!(search(&root, "the format of cooperation", 10).len(), 1);
    }

    /// A notebook with one page, a picture in it, and the picture's companion files.
    fn picture_fixture(t: &TempDir) -> (PathBuf, PathBuf) {
        let s = Settings::at(t.path().join("s.toml"));
        let root = t.path().join("nb");
        let nb = ops::create_notebook(&root, "NB", None, &s).expect("nb");
        let a = ops::create_node(&nb, "Receipts", NodeKind::Page, Some(PageFormat::Html), &s).expect("a");
        save_body(&a, "<h1>Receipts</h1><p>Paid in cash.</p><img src=\"assets/receipt.png\" alt=\"a bakery receipt\">").expect("save");
        let assets = a.join("assets");
        std::fs::create_dir_all(&assets).expect("assets");
        std::fs::write(assets.join("receipt.png"), PICTURE).expect("picture");
        std::fs::write(
            assets.join("receipt.png.ocr.json"),
            ocr_json_for(&[
                ("Sourdough 6.00", corners([10.0, 20.0, 110.0, 20.0, 110.0, 40.0, 10.0, 40.0])),
                ("Flat white 4.50", corners([20.0, 50.0, 100.0, 50.0, 100.0, 70.0, 20.0, 70.0])),
            ]),
        )
        .expect("ocr file");
        std::fs::write(assets.join("notes.txt"), "a text file the user wrote").expect("users own file");
        (root, a)
    }

    #[test]
    fn a_word_in_picture_text_finds_the_page_with_that_picture() {
        let t = TempDir::new("search-ranked-ocr");
        let (root, page) = picture_fixture(&t);
        let hits = ranked(&root, &[], "sourdough", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, page);
        assert_eq!(hits[0].source, Source::Picture);
    }

    #[test]
    fn a_page_needs_every_query_word_and_its_snippet_shows_the_match() {
        let t = TempDir::new("search-and-words");
        let (root, page) = picture_fixture(&t);
        assert!(ranked(&root, &[], "cash unicorn", 10).iter().all(|h| h.path != page), "a page missing one word does not qualify");
        assert!(ranked(&root, &[], "   ", 10).is_empty(), "a blank query finds nothing");
        let hits = ranked(&root, &[], "cash", 10);
        assert!(hits.iter().any(|h| h.path == page && h.snippet.contains("cash")), "{hits:?}");
    }

    #[test]
    fn a_long_page_gets_a_snippet_around_the_match_not_its_first_words() {
        let filler = "lorem ipsum dolor sit amet ".repeat(30);
        let body = format!("{filler}the needle is here {filler}");
        let snippet = snippet_around(&body, &["needle".to_string()]);
        assert!(snippet.contains("needle"), "{snippet}");
        assert!(snippet.chars().count() <= 120 && !snippet.contains('\n'));
    }

    #[test]
    fn ranked_search_matches_exact_emoji_and_unaccented_words_in_either_format() {
        let t = TempDir::new("search-ranked-unicode");
        let s = Settings::at(t.path().join("s.toml"));
        let root = t.path().join("nb");
        let nb = ops::create_notebook(&root, "NB", None, &s).expect("nb");
        let html = ops::create_node(&nb, "HTML", NodeKind::Page, Some(PageFormat::Html), &s).expect("html");
        let md = ops::create_node(&nb, "Markdown 🇨🇦", NodeKind::Page, Some(PageFormat::Cmgfm), &s).expect("md");
        let filler = "intro ".repeat(40);
        save_body(&html, &format!("<p>{filler}café السَّلَامُ 👩🏽‍💻</p>")).expect("save html");
        save_body(&md, "café السَّلَامُ 👩‍💻\n").expect("save markdown");
        let hits = ranked(&root, &[], "cafe السلام", 10);
        assert_eq!(hits.len(), 2, "{hits:?}");
        assert!(hits.iter().any(|hit| hit.path == md));
        let hits = ranked(&root, &[], "cafe السلام 👩🏽‍💻", 10);
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].path, html);
        assert!(hits[0].snippet.contains("café السَّلَامُ 👩🏽‍💻"), "{hits:?}");
        let snippet = &hits[0].snippet;
        let matches: Vec<&str> = snippet_matches(snippet, "cafe السلام 👩🏽‍💻").into_iter().map(|range| &snippet[range]).collect();
        assert_eq!(matches, ["café", "السَّلَامُ", "👩🏽‍💻"]);
        assert_eq!(ranked(&root, &[], "🇨🇦", 10)[0].path, md);
        assert!(ranked(&root, &[], "cafe 🇨🇲", 10).is_empty());
    }

    #[test]
    fn a_chinese_or_japanese_run_is_found_only_as_a_whole_run() {
        // Documented limit: there is no word segmentation for CJK, so the whole run is the word.
        let t = TempDir::new("search-cjk");
        let s = Settings::at(t.path().join("s.toml"));
        let root = t.path().join("nb");
        let nb = ops::create_notebook(&root, "NB", None, &s).expect("nb");
        let page = ops::create_node(&nb, "Weather", NodeKind::Page, Some(PageFormat::Html), &s).expect("page");
        save_body(&page, "<p>今日は良い天気です</p>").expect("save");
        assert_eq!(ranked(&root, &[], "今日は良い天気です", 10).len(), 1, "the whole run is found");
        assert!(ranked(&root, &[], "天気", 10).is_empty(), "a part of the run is not, until segmentation exists");
    }

    #[test]
    fn malformed_box_records_are_skipped_and_the_hit_still_found() {
        let t = TempDir::new("search-malformed-lines");
        let (root, page) = picture_fixture(&t);
        let assets = page.join("assets");
        std::fs::write(
            assets.join("receipt.png.ocr.json"),
            ocr_json_for(&[
                ("Sourdough", corners([0.0, 0.0, 110.0, 0.0, 110.0, 40.0, 10.0, 40.0])),
                ("Sourdough", serde_json::json!([[1.0, 2.0], [3.0, 4.0], [5.0, 6.0]])),
            ]),
        )
        .expect("bad ocr file");
        let hits = ranked(&root, &[], "sourdough", 10);
        let hit = hits.iter().find(|h| h.path == page).expect("the page is still found from its text");
        assert_eq!(hit.boxes.len(), 1, "the valid line is a box, the malformed one is not: {:?}", hit.boxes);
    }

    /// One line with no polygon, or no text, does not hide the other lines of the file from search.
    #[test]
    fn a_line_without_polygon_or_text_does_not_drop_the_file() {
        let t = TempDir::new("search-missing-keys");
        let (root, page) = picture_fixture(&t);
        let good = ("Sourdough", corners([0.0, 0.0, 110.0, 0.0, 110.0, 40.0, 10.0, 40.0]));
        let mut value: serde_json::Value = serde_json::from_str(&ocr_json_for(&[good])).expect("json");
        value["lines"].as_array_mut().expect("lines").extend([
            serde_json::json!({ "text": "no polygon" }),
            serde_json::json!({ "polygon": corners([0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0]) }),
        ]);
        std::fs::write(page.join("assets").join("receipt.png.ocr.json"), value.to_string()).expect("ocr file");
        let hits = ranked(&root, &[], "sourdough", 10);
        let hit = hits.iter().find(|h| h.path == page).expect("the page is found from its text");
        assert_eq!(hit.boxes.len(), 1, "the good line still counts: {:?}", hit.boxes);
    }

    #[test]
    fn the_page_with_more_matches_ranks_first() {
        let t = TempDir::new("search-order");
        let s = Settings::at(t.path().join("s.toml"));
        let root = t.path().join("nb");
        let nb = ops::create_notebook(&root, "NB", None, &s).expect("nb");
        let once = ops::create_node(&nb, "Once", NodeKind::Page, Some(PageFormat::Html), &s).expect("once");
        save_body(&once, "<p>bread on the table</p>").expect("save");
        let often = ops::create_node(&nb, "Often", NodeKind::Page, Some(PageFormat::Html), &s).expect("often");
        save_body(&often, "<p>bread, more bread, and bread again</p>").expect("save");
        let hits = ranked(&root, &[], "bread", 10);
        assert_eq!(hits.len(), 2, "{hits:?}");
        assert_eq!(hits[0].title, "Often", "{hits:?}");
        assert!(hits[0].score >= hits[1].score);
    }

    #[test]
    fn a_word_in_alt_text_finds_the_page_with_that_picture() {
        let t = TempDir::new("search-ranked-alt");
        let (root, page) = picture_fixture(&t);
        let hits = ranked(&root, &[], "bakery", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, page);
        assert_eq!(hits[0].source, Source::Alt);
    }

    #[test]
    fn the_page_text_is_searched_too_and_one_page_is_one_hit() {
        let t = TempDir::new("search-ranked-page");
        let (root, page) = picture_fixture(&t);
        let hits = ranked(&root, &[], "cash receipt", 10);
        assert_eq!(hits.iter().filter(|h| h.path == page).count(), 1, "one hit per page");
        assert!(matches!(hits[0].source, Source::Page | Source::Alt), "the best text of the page is reported: {:?}", hits[0].source);
    }

    #[test]
    fn a_text_file_that_is_not_a_picture_companion_is_not_indexed() {
        let t = TempDir::new("search-ranked-users-file");
        let (root, _) = picture_fixture(&t);
        assert!(ranked(&root, &[], "wrote", 10).is_empty(), "the user's own text file is not searched");
    }

    /// A page with handwriting in its ink file, and the text read from it kept in assets (issue #549).
    fn ink_fixture(t: &TempDir) -> (PathBuf, PathBuf) {
        let s = Settings::at(t.path().join("s.toml"));
        let root = t.path().join("nb");
        let nb = ops::create_notebook(&root, "NB", None, &s).expect("nb");
        let a = ops::create_node(&nb, "Errands", NodeKind::Page, Some(PageFormat::Cmgfm), &s).expect("a");
        save_body(&a, "# Errands\n\nTyped notes.\n").expect("save");
        let mut drawing = notecraft_ink::Drawing::new(600.0, 800.0);
        let mut stroke = notecraft_ink::Stroke::new(notecraft_ink::Tool::Pen, notecraft_ink::Rgb::BLACK, 3.0);
        stroke.dabs = vec![notecraft_ink::Dab::new(100.0, 50.0, 1.0), notecraft_ink::Dab::new(180.0, 50.0, 1.0)];
        drawing.strokes.push(stroke);
        std::fs::write(a.join("ink.svg"), notecraft_ink::svg::write(&drawing, notecraft_ink::svg::Flavour::Editable)).expect("ink");
        let assets = a.join("assets");
        std::fs::create_dir_all(&assets).expect("assets");
        let mut reading: serde_json::Value = serde_json::from_str(&ocr_json_for(&[
            ("Buy marmalade", corners([100.0, 40.0, 180.0, 40.0, 180.0, 60.0, 100.0, 60.0])),
            ("Call Sam", corners([100.0, 70.0, 150.0, 70.0, 150.0, 90.0, 100.0, 90.0])),
        ]))
        .expect("reading");
        reading["picture"]["name"] = serde_json::json!("ink.svg");
        reading["picture"]["sha256"] = serde_json::json!(crate::fingerprint::of_file(&a.join("ink.svg")).expect("fingerprint"));
        std::fs::write(assets.join("ink.svg.ocr.json"), reading.to_string()).expect("ocr file");
        (root, a)
    }

    #[test]
    fn handwriting_is_found_with_where_it_is_on_the_page() {
        let t = TempDir::new("search-ranked-ink");
        let (root, page) = ink_fixture(&t);
        let hits = ranked(&root, &[], "marmalade", 10);
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].source, Source::Handwriting);
        assert_eq!(hits[0].path, page);
        assert_eq!(hits[0].picture.as_deref(), Some(page.join("ink.svg").as_path()), "the hit names the ink file");
        assert_eq!(hits[0].boxes.len(), 1, "only the line with the word is outlined: {hits:?}");
        assert_eq!(hits[0].boxes[0][0], [100.0, 40.0], "the box is in page points");
        assert!(hits[0].snippet.to_lowercase().contains("marmalade"), "{}", hits[0].snippet);
        assert_eq!(ranked(&root, &[], "typed", 10)[0].source, Source::Page, "the typed text is still the page's own");
    }

    #[test]
    fn attached_svg_with_the_same_name_does_not_take_over_ink_search() {
        let t = TempDir::new("search-ink-name-collision");
        let (root, page) = ink_fixture(&t);
        let ink = page.join("ink.svg");
        std::fs::write(page.join("assets/ink.svg"), "<svg xmlns=\"http://www.w3.org/2000/svg\"/>").expect("attachment");
        let hits = ranked(&root, &[], "marmalade", 10);
        assert_eq!(hits[0].source, Source::Handwriting);
        assert_eq!(hits[0].picture.as_deref(), Some(ink.as_path()));
        assert_eq!(hits[0].ink_fingerprint, Some(crate::fingerprint::of_file(&ink).expect("hash")));
        std::fs::remove_file(ink).expect("remove the ink");
        assert!(ranked(&root, &[], "marmalade", 10).is_empty(), "an ink reading cannot become attached-picture text");
    }

    #[test]
    fn changed_handwriting_is_not_found_until_its_reading_is_updated() {
        let t = TempDir::new("search-stale-handwriting");
        let (root, page) = ink_fixture(&t);
        assert_eq!(ranked(&root, &[], "marmalade", 10).len(), 1);
        let ink = page.join("ink.svg");
        let (mut drawing, _) = notecraft_ink::svg::read(&std::fs::read_to_string(&ink).expect("ink")).expect("drawing");
        drawing.strokes[0].dabs[0].x += 10.0;
        std::fs::write(&ink, notecraft_ink::svg::write(&drawing, notecraft_ink::svg::Flavour::Editable)).expect("changed ink");
        assert!(ranked(&root, &[], "marmalade", 10).is_empty(), "an old reading no longer describes the ink");
        assert_eq!(ranked(&root, &[], "typed", 10)[0].source, Source::Page);
    }

    #[test]
    fn a_handwriting_reading_without_its_ink_file_is_not_searched() {
        let t = TempDir::new("search-ranked-ink-gone");
        let (root, page) = ink_fixture(&t);
        std::fs::remove_file(page.join("ink.svg")).expect("the ink file");
        assert!(ranked(&root, &[], "marmalade", 10).is_empty(), "a reading left behind by ink that was removed is not found");
        // Nor is a file named like a reading of a drawing that is not ink.
        std::fs::write(page.join("ink.svg"), "<svg xmlns=\"http://www.w3.org/2000/svg\"/>").expect("a plain drawing");
        assert!(ranked(&root, &[], "marmalade", 10).is_empty(), "only a NoteCraft ink file has handwriting");
    }

    #[test]
    fn the_companion_text_is_derived_so_removing_it_drops_the_match() {
        let t = TempDir::new("search-ranked-derived");
        let (root, page) = picture_fixture(&t);
        assert_eq!(ranked(&root, &[], "sourdough", 10).len(), 1);
        std::fs::remove_file(page.join("assets").join("receipt.png.ocr.json")).expect("the companion exists");
        assert!(ranked(&root, &[], "sourdough", 10).is_empty(), "the index is rebuilt from the files that remain");
    }

    /// A6 and A7 on the POC notebook. Set NOTECRAFT_OCR_POC_ROOT to the folder that holds the
    /// POC notebook (the private test set); run with --ignored.
    fn poc_root() -> PathBuf {
        std::env::var_os("NOTECRAFT_OCR_POC_ROOT").map(PathBuf::from).expect("set NOTECRAFT_OCR_POC_ROOT to the folder holding the POC notebook")
    }

    #[test]
    #[ignore = "needs NOTECRAFT_OCR_POC_ROOT; run with --ignored"]
    fn a6_sourdough_finds_the_receipt_page() {
        let hits = ranked(&poc_root(), &[], "sourdough", 10);
        let hit = hits.iter().find(|h| h.path.ends_with("receipt-photo")).expect("the receipt page is found");
        assert_eq!(hit.source, Source::Picture, "the word is in the text read from the picture: {hit:?}");
    }

    #[test]
    #[ignore = "needs NOTECRAFT_OCR_POC_ROOT; run with --ignored"]
    fn a7_an_alt_text_word_finds_the_page_with_the_picture() {
        let hits = ranked(&poc_root(), &[], "tuesday", 10);
        let hit = hits.iter().find(|h| h.path.ends_with("receipt-photo")).expect("the receipt page is found");
        assert_eq!(hit.source, Source::Alt, "the word is only in the alt text: {hit:?}");
    }

    #[test]
    fn a_picture_hit_carries_the_boxes_of_the_matching_lines() {
        let t = TempDir::new("search-ranked-boxes");
        let (root, page) = picture_fixture(&t);
        let hits = ranked(&root, &[], "sourdough", 10);
        let hit = &hits[0];
        assert_eq!(hit.picture.as_deref(), Some(page.join("assets").join("receipt.png").as_path()));
        assert_eq!(hit.boxes, vec![[[10.0, 20.0], [110.0, 20.0], [110.0, 40.0], [10.0, 40.0]]], "only the line with the word");
    }

    #[test]
    fn an_alt_text_hit_has_no_boxes() {
        let t = TempDir::new("search-ranked-no-boxes");
        let (root, _) = picture_fixture(&t);
        let hits = ranked(&root, &[], "bakery", 10);
        assert!(hits[0].boxes.is_empty());
    }

    // ---------- the ranked search cache (issue #460) ----------

    /// Gives every file under `dir` a modification time `minutes_ago` minutes in the past, the way
    /// files look a while after they were last written. Only then does the search keep their texts.
    fn age(dir: &Path, minutes_ago: u64) {
        let when = std::time::SystemTime::now() - std::time::Duration::from_secs(60 * minutes_ago);
        for entry in std::fs::read_dir(dir).expect("folder") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                age(&path, minutes_ago);
            } else {
                std::fs::File::options().write(true).open(&path).expect("file").set_modified(when).expect("set the time");
            }
        }
    }

    #[test]
    fn a_page_edit_of_the_same_size_is_found_after_the_index_was_kept() {
        let t = TempDir::new("ranked-cache-edit");
        let root = fixture(&t);
        age(&root, 60);
        assert_eq!(ranked(&root, &[], "budget", 10).len(), 1);
        assert_eq!(ranked(&root, &[], "budget", 10).len(), 1, "the kept index gives the same answer");
        let minutes = ranked(&root, &[], "budget", 10)[0].path.clone();
        // "budget" becomes "bucket": the page file keeps its size, only its time tells.
        save_body(&minutes, "# Minutes\n\n- [ ] Review the caf\u{e9} bucket\n").expect("edit");
        age(&minutes, 30);
        assert!(ranked(&root, &[], "budget", 10).is_empty(), "the old word is gone");
        assert_eq!(ranked(&root, &[], "bucket", 10).len(), 1, "the new word is found");
    }

    #[test]
    fn a_renamed_page_is_let_go_while_another_page_keeps_the_index_from_being_kept() {
        let t = TempDir::new("ranked-cache-prune");
        let root = fixture(&t);
        let s = Settings::at(t.path().join("s.toml"));
        let old = ops::create_node(&root.join("nb"), "Plans", NodeKind::Page, Some(PageFormat::Cmgfm), &s).expect("another page");
        save_body(&old, "# Plans\n\nBuy marmalade.\n").expect("save");
        age(&root, 60);
        // A page written just now: no index over the notebook is kept while it settles.
        let minutes = ranked(&root, &[], "budget", 10)[0].path.clone();
        save_body(&minutes, "# Minutes\n\nThe budget again.\n").expect("edit at once");
        // The search above kept an index, which may hold the page: start with none.
        forget_under(&root);
        assert_eq!(ranked(&root, &[], "marmalade", 10)[0].path, old);
        let new = old.with_file_name("renamed");
        std::fs::rename(&old, &new).expect("rename the page's folder");
        assert_eq!(ranked(&root, &[], "marmalade", 10)[0].path, new);
        let kept = |page: &Path| cache().pages.contains_key(page);
        assert!(!kept(&old), "the text is not held under the old name");
    }

    #[test]
    fn a_page_written_a_moment_ago_is_read_again_every_time() {
        let t = TempDir::new("ranked-cache-fresh");
        let root = fixture(&t);
        assert_eq!(ranked(&root, &[], "budget", 10).len(), 1);
        let minutes = ranked(&root, &[], "budget", 10)[0].path.clone();
        save_body(&minutes, "# Minutes\n\n- [ ] Review the caf\u{e9} bucket\n").expect("edit at once");
        assert!(ranked(&root, &[], "budget", 10).is_empty());
        assert_eq!(ranked(&root, &[], "bucket", 10).len(), 1);
    }

    #[test]
    fn changed_picture_text_and_boxes_are_found_after_the_index_was_kept() {
        let t = TempDir::new("ranked-cache-ocr");
        let (root, page) = picture_fixture(&t);
        age(&root, 60);
        assert_eq!(ranked(&root, &[], "sourdough", 10).len(), 1);
        let assets = page.join("assets");
        std::fs::write(
            assets.join("receipt.png.ocr.json"),
            ocr_json_for(&[
                ("Rye loaf 6.00", corners([1.0, 2.0, 3.0, 2.0, 3.0, 4.0, 1.0, 4.0])),
                ("Flat white 4.50", corners([20.0, 50.0, 100.0, 50.0, 100.0, 70.0, 20.0, 70.0])),
            ]),
        )
        .expect("new ocr file");
        age(&assets, 30);
        assert!(ranked(&root, &[], "sourdough", 10).is_empty(), "the old picture text is gone");
        let hits = ranked(&root, &[], "rye", 10);
        assert_eq!(hits.len(), 1, "the new picture text is found");
        assert_eq!(hits[0].boxes, vec![[[1.0, 2.0], [3.0, 2.0], [3.0, 4.0], [1.0, 4.0]]], "with the new boxes");
    }

    #[test]
    fn a_removed_or_added_picture_is_seen_after_the_index_was_kept() {
        let t = TempDir::new("ranked-cache-picture");
        let (root, page) = picture_fixture(&t);
        age(&root, 60);
        assert_eq!(ranked(&root, &[], "sourdough", 10).len(), 1);
        let picture = page.join("assets").join("receipt.png");
        std::fs::remove_file(&picture).expect("remove the picture");
        assert!(ranked(&root, &[], "sourdough", 10).is_empty(), "the text of a removed picture no longer counts");
        std::fs::write(&picture, PICTURE).expect("add the picture back");
        age(&root, 20);
        assert_eq!(ranked(&root, &[], "sourdough", 10).len(), 1, "an added picture's text counts again");
    }

    /// A synced picture may be listed, with its size and time, while its bytes cannot be read yet.
    #[cfg(unix)]
    #[test]
    fn a_picture_that_could_not_be_checked_is_tried_again_by_the_next_search() {
        use std::os::unix::fs::PermissionsExt;
        let t = TempDir::new("search-unreadable-picture");
        let (root, page) = picture_fixture(&t);
        let picture = page.join("assets").join("receipt.png");
        age(&root, 60);
        let allow = |mode| std::fs::set_permissions(&picture, std::fs::Permissions::from_mode(mode)).expect("permissions");
        allow(0o000);
        if std::fs::read(&picture).is_ok() {
            return; // Run as root, which reads every file: there is nothing to see here.
        }
        assert!(ranked(&root, &[], "sourdough", 10).is_empty(), "text that cannot be checked is not shown");
        assert_eq!(ranked(&root, &[], "cash", 10).len(), 1, "the rest of the page is still found");
        allow(0o644);
        assert_eq!(ranked(&root, &[], "sourdough", 10).len(), 1, "found again, though the size and time never changed");
    }

    #[test]
    fn text_of_a_replaced_picture_is_not_found_until_the_new_one_is_read() {
        for kept in [false, true] {
            let t = TempDir::new("search-stale-picture");
            let (root, page) = picture_fixture(&t);
            let assets = page.join("assets");
            if kept {
                age(&root, 60);
            }
            assert_eq!(ranked(&root, &[], "sourdough", 10).len(), 1, "found while the picture is the one read (kept index: {kept})");
            // The same name and size: only the bytes and the time tell the two pictures apart.
            let replacement = b"another picture here";
            assert_eq!(replacement.len(), PICTURE.len());
            std::fs::write(assets.join("receipt.png"), replacement).expect("replace the picture");
            if kept {
                age(&assets, 30);
            }
            assert!(ranked(&root, &[], "sourdough", 10).is_empty(), "the old picture's text is gone (kept index: {kept})");
            assert_eq!(ranked(&root, &[], "bakery", 10)[0].source, Source::Alt, "the written alt text is still found (kept index: {kept})");
            let reading = ocr_json_for(&[("Rye loaf 6.00", corners([1.0, 2.0, 3.0, 2.0, 3.0, 4.0, 1.0, 4.0]))]);
            std::fs::write(assets.join("receipt.png.ocr.json"), reading.replace(&sha256_of(PICTURE), &sha256_of(replacement))).expect("read again");
            if kept {
                age(&assets, 20);
            }
            assert_eq!(ranked(&root, &[], "rye", 10).len(), 1, "the new picture's text is found once read (kept index: {kept})");
        }
    }

    #[test]
    fn a_deleted_page_is_not_found_after_the_index_was_kept() {
        let t = TempDir::new("ranked-cache-delete");
        let root = fixture(&t);
        age(&root, 60);
        let minutes = ranked(&root, &[], "budget", 10)[0].path.clone();
        std::fs::remove_dir_all(&minutes).expect("delete the page");
        assert!(ranked(&root, &[], "budget", 10).is_empty());
    }

    #[test]
    fn a_page_scope_and_the_whole_folder_are_kept_apart() {
        let t = TempDir::new("ranked-cache-scopes");
        let root = fixture(&t);
        age(&root, 60);
        let all = ranked(&root, &[], "budget", 10);
        let parent = all[0].path.parent().expect("parent page").to_path_buf();
        assert!(ranked_under(&parent, "budget", 10).is_empty(), "the parent page alone does not say budget");
        assert_eq!(ranked(&root, &[], "budget", 10).len(), 1, "the whole folder still does");
    }
}
