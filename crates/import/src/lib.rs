#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
//! NoteCraft importer (layer L3): a folder of OneNote section files into a NoteCraft notebook tree.
//!
//! ```text
//! discover  ->  plan  ->  read  ->  convert  ->  write  ->  report
//! ```
//!
//! The source is only ever read. Each section file is read, converted and written on its own,
//! so memory is bounded by the largest file, and a file that cannot be read costs that file,
//! not the run. The rules for what the folders and pages look like are the store's; this crate
//! only asks the store to make them.

pub mod convert;
pub mod discover;
mod file_data;
mod ink;
pub mod joplin;
pub mod notebook;
pub mod obsidian;
pub mod package;
#[cfg(not(target_arch = "wasm32"))]
mod tagged;
/// The browser build cannot read a section file itself, so it has no tag reader: every section
/// is read by the other reader.
#[cfg(target_arch = "wasm32")]
mod tagged {
    use notecraft_formats::markdown::Block;
    use std::path::Path;

    #[derive(Clone, Debug, PartialEq)]
    pub struct TaggedPage {
        pub title: String,
        pub level: i32,
        pub blocks: Vec<Block>,
    }

    pub fn read(_path: &Path, _first_row_header: bool) -> Result<Option<Vec<TaggedPage>>, String> {
        Ok(None)
    }
}

use convert::{Loss, convert_with_assets};
use discover::{Planned, Scan};
use file_data::FileData;
use notecraft_formats::boxes;
use notecraft_formats::markdown::{Block, Span};
use notecraft_formats::render::{blocks_to_html, blocks_to_markdown};
use notecraft_model::text::{Dir, direction};
use notecraft_model::{NodeKind, PageFormat};
use notecraft_onenote::{OneError, Page, Section, Toc};
use notecraft_store::tree::{child_dirs, read_node};
use notecraft_store::{Settings, assets, ops, page, recycle};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// What to do when the destination already holds a section with the same name.
/// Why a section saved in OneNote's OneDrive packaging is left out (issue #19).
pub const PACKAGED: &str = "saved in OneNote's OneDrive format (FSSHTTPB) and could not be read";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Existing {
    /// Leave it alone, so running the import twice changes nothing.
    #[default]
    Skip,
    /// Import beside it, under a name made unique by the store.
    Keep,
    /// Import again, then move the old section to the recycle bin. The old section is
    /// kept, untouched, until the replacement is complete.
    Replace,
}

#[derive(Clone, Debug)]
pub struct Options {
    /// A folder of `.one` files and optional `.onetoc2` metadata (searched recursively), or one `.one` file.
    pub source: PathBuf,
    /// The notebooks folder to write into.
    pub dest: PathBuf,
    /// The format of every page written.
    pub format: PageFormat,
    /// Import older dated copies of a section too, named with their date.
    pub all_versions: bool,
    /// Plan and report, write nothing.
    pub dry_run: bool,
    pub existing: Existing,
    /// Only sections whose notebook, group or section name contains one of these words
    /// (ignoring case). Empty means all.
    pub only: Vec<String>,
    /// Everything goes into one notebook of this title, and every folder under the source
    /// becomes a section group in it (issue #19: the window imports one notebook folder at a
    /// time). `None` is the backup layout, where each top folder is a notebook of its own.
    pub notebook: Option<String>,
    /// Set from another thread to stop before the next section.
    pub cancelled: Option<Arc<AtomicBool>>,
}

impl Options {
    pub fn new(source: impl Into<PathBuf>, dest: impl Into<PathBuf>) -> Options {
        Options {
            source: source.into(),
            dest: dest.into(),
            format: PageFormat::Html,
            all_versions: false,
            dry_run: false,
            existing: Existing::default(),
            only: Vec::new(),
            notebook: None,
            cancelled: None,
        }
    }
}

/// Something that happened, for a progress display.
#[derive(Clone, Debug)]
pub enum Event<'a> {
    Found { sections: usize, copies_skipped: usize, tocs_read: usize, ignored: usize },
    Section { index: usize, total: usize, label: &'a str },
    Done,
}

/// A section that was not imported, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    pub label: String,
    pub reason: String,
    /// The section file that was left out, when it was one.
    pub file: Option<PathBuf>,
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub dry_run: bool,
    pub files_found: usize,
    pub sections_planned: usize,
    /// Older dated copies that were not imported because a newer one was.
    pub older_copies_left: usize,
    /// `.onepkg` packages that could not be unpacked, and so were not imported.
    pub ignored: usize,
    /// `.onepkg` packages unpacked and imported from (issue #17).
    pub packages: usize,
    /// `.onetoc2` files found, successfully read, or failed to read or parse.
    pub toc_files_found: usize,
    pub toc_files_read: usize,
    pub toc_files_failed: usize,
    pub notebooks_made: usize,
    pub sections_imported: usize,
    pub sections_recovered: usize,
    pub pages: usize,
    pub subpages: usize,
    pub deepest: usize,
    pub empty_pages_left: usize,
    pub rtl_pages: usize,
    pub images: usize,
    pub files: usize,
    pub tables: usize,
    /// Pages that had handwriting or drawings, and the strokes brought over.
    pub ink_pages: usize,
    pub ink_strokes: usize,
    /// Pages written from a section the tag reader read (see [`tagged`]).
    pub tagged_pages: usize,
    /// Sections read by the tag reader rather than the other reader.
    pub tagged_sections: usize,
    pub loss: Loss,
    pub skipped: Vec<Skipped>,
    /// The run was stopped before every section was read.
    pub cancelled: bool,
    pub elapsed: Duration,
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mode = if self.dry_run { " (dry run, nothing written)" } else { "" };
        writeln!(f, "OneNote import{mode}")?;
        writeln!(f, "  files found: {}  sections: {}  older copies left out: {}", self.files_found, self.sections_planned, self.older_copies_left)?;
        if self.toc_files_found > 0 {
            writeln!(
                f,
                "  notebook table-of-contents files: {} found, {} read, {} failed",
                self.toc_files_found, self.toc_files_read, self.toc_files_failed
            )?;
        }
        if self.packages > 0 {
            writeln!(f, "  OneNote packages unpacked: {}", self.packages)?;
        }
        if self.ignored > 0 {
            writeln!(f, "  OneNote packages that could not be unpacked: {}", self.ignored)?;
        }
        if !self.dry_run {
            writeln!(
                f,
                "  notebooks made: {}  sections imported: {}  pages: {} (sub-pages: {}, deepest level: {})",
                self.notebooks_made, self.sections_imported, self.pages, self.subpages, self.deepest
            )?;
            writeln!(
                f,
                "  pictures: {}  attached files: {}  tables: {}  right-to-left pages: {}",
                self.images, self.files, self.tables, self.rtl_pages
            )?;
            if self.ink_pages > 0 {
                writeln!(f, "  handwriting and drawings: {} strokes on {} pages", self.ink_strokes, self.ink_pages)?;
            }
            if self.loss.missing_ink > 0 {
                writeln!(f, "  pen strokes or drawings NOT carried over: {} (each such page says so)", self.loss.missing_ink)?;
            }
            if self.sections_recovered > 0 {
                writeln!(f, "  sections whose page order is a guess (no section node in the file): {}", self.sections_recovered)?;
            }
            if self.empty_pages_left > 0 {
                writeln!(f, "  blank untitled pages left out: {}", self.empty_pages_left)?;
            }
            let l = &self.loss;
            if l.underlined_runs + l.math_runs + l.missing_data + l.unviewable_images > 0 {
                writeln!(
                    f,
                    "  not carried over: underline {} runs, math marks {} runs, missing picture or file data {}, pictures a browser cannot show {} (kept as files)",
                    l.underlined_runs, l.math_runs, l.missing_data, l.unviewable_images
                )?;
            }
        }
        if !self.skipped.is_empty() {
            writeln!(f, "  skipped: {}", self.skipped.len())?;
            let mut reasons: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
            for s in &self.skipped {
                *reasons.entry(s.reason.as_str()).or_default() += 1;
            }
            for (reason, n) in reasons {
                writeln!(f, "    {n} x {reason}")?;
            }
        }
        write!(f, "  took {:.1} s", self.elapsed.as_secs_f64())
    }
}

/// Runs the import.
pub fn run(options: &Options, progress: &mut dyn FnMut(&Event)) -> Result<Report, String> {
    let started = Instant::now();
    if !options.source.exists() {
        return Err(format!("the source {} does not exist", options.source.display()));
    }
    // A package given on its own is not a section file: what is inside it is scanned instead.
    let mut scan: Scan = if package::is_package(&options.source) { Scan::default() } else { discover::scan(&options.source) };
    // OneNote packages: each is unpacked into a folder named after it, and what is inside is
    // imported as a notebook of that name. The folder is removed when the run ends.
    let packages: Vec<PathBuf> = if package::is_package(&options.source) { vec![options.source.clone()] } else { std::mem::take(&mut scan.ignored) };
    let scratch = if packages.is_empty() { None } else { Some(package::Scratch::new()?) };
    let mut unpacked = 0;
    let mut failed: Vec<Skipped> = Vec::new();
    for (i, pkg) in packages.iter().enumerate() {
        let Some(scratch) = scratch.as_ref() else { break };
        let name = clean_title(&pkg.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(), "OneNote package");
        // The notebook's name is the folder's: one folder per package, under a root of its own,
        // so two packages never share a notebook folder however they are named.
        let root = scratch.path.join(i.to_string());
        let folder = package::safe_name(&name).map_or_else(|| root.join("OneNote package"), |rel| root.join(rel));
        match package::unpack(pkg, &folder) {
            Ok(_) => {
                let inner = discover::scan(&root);
                scan.files.extend(inner.files);
                scan.tocs.extend(inner.tocs);
                unpacked += 1;
            }
            Err(reason) => {
                failed.push(Skipped { label: pkg.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), reason, file: None })
            }
        }
    }
    let mut report = Report {
        dry_run: options.dry_run,
        files_found: scan.files.len(),
        ignored: failed.len(),
        packages: unpacked,
        toc_files_found: scan.tocs.len(),
        skipped: failed,
        ..Report::default()
    };
    let loaded_tocs: Vec<LoadedToc> = scan
        .tocs
        .iter()
        .filter_map(|file| match fs::read(&file.path).ok().and_then(|bytes| notecraft_onenote::read_toc(&bytes).ok()) {
            Some(toc) => {
                report.toc_files_read += 1;
                Some(LoadedToc { folders: file.folders.clone(), toc })
            }
            None => {
                report.toc_files_failed += 1;
                None
            }
        })
        .collect();
    let all = discover::plan(&scan.files, options.all_versions);
    report.older_copies_left = scan.files.len().saturating_sub(all.len());
    let mut planned: Vec<Planned> = all.into_iter().filter(|p| wanted(p, &options.only)).collect();
    // Within a folder, sections are made in the order the notebook's table of contents gives
    // them, which is the order OneNote showed them in; a section it does not list comes after,
    // by name. Each new section is placed after the last, so this is the order they keep.
    planned.sort_by_cached_key(|p| {
        let folders: Vec<String> = p.file.folders.iter().map(|f| f.to_lowercase()).collect();
        (folders, section_order_for(&p.file, &loaded_tocs).unwrap_or(u64::MAX), p.file.name.to_lowercase())
    });
    report.sections_planned = planned.len();
    progress(&Event::Found {
        sections: planned.len(),
        copies_skipped: report.older_copies_left,
        tocs_read: report.toc_files_read,
        ignored: report.ignored,
    });

    let fallback = loose_notebook_name(&options.source);
    let settings = Settings::default_location();
    if !options.dry_run {
        fs::create_dir_all(&options.dest).map_err(|e| format!("cannot create {}: {e}", options.dest.display()))?;
    }
    let total = planned.len();
    // Notebooks and section groups this run makes, with whether each is a notebook. One
    // that still holds no section when the run ends is removed again, so a failed import
    // leaves no empty notebook behind; one that gained a section is kept, even when a
    // later section failed.
    let mut created: Vec<(PathBuf, bool)> = Vec::new();
    for (i, item) in planned.iter().enumerate() {
        if options.cancelled.as_ref().is_some_and(|c| c.load(Ordering::Relaxed)) {
            report.cancelled = true;
            break;
        }
        let label = label_of(item, &fallback);
        progress(&Event::Section { index: i + 1, total, label: &label });
        if options.dry_run {
            continue;
        }
        // A section counts only once it is complete: a write failure part way through
        // must not leave its pages, pictures or tags in the totals.
        let before = report.clone();
        if let Err(reason) = import_section(options, &settings, item, &fallback, &loaded_tocs, &mut report, &mut created) {
            report = before;
            report.skipped.push(Skipped { label, reason, file: Some(item.file.path.clone()) });
        }
    }
    remove_empty_created(&created);
    report.notebooks_made = created.iter().filter(|(path, notebook)| *notebook && path.is_dir()).count();
    progress(&Event::Done);
    report.elapsed = started.elapsed();
    Ok(report)
}

fn wanted(p: &Planned, only: &[String]) -> bool {
    if only.is_empty() {
        return true;
    }
    let hay: Vec<String> = p.file.folders.iter().chain(std::iter::once(&p.file.name)).map(|s| s.to_lowercase()).collect();
    only.iter().any(|w| {
        let w = w.to_lowercase();
        hay.iter().any(|h| h.contains(&w))
    })
}

fn loose_notebook_name(source: &Path) -> String {
    let dir = if source.is_file() { source.parent().unwrap_or(source) } else { source };
    let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if name.trim().is_empty() || name.eq_ignore_ascii_case("backup") { "OneNote import".to_string() } else { name }
}

fn label_of(p: &Planned, fallback: &str) -> String {
    let mut parts: Vec<&str> = if p.file.folders.is_empty() { vec![fallback] } else { p.file.folders.iter().map(String::as_str).collect() };
    parts.push(&p.file.name);
    parts.join(" / ")
}

/// A title the store will accept: no control characters, not empty, not too long.
pub fn clean_title(text: &str, fallback: &str) -> String {
    let t: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    let t: String = t.chars().take(ops::MAX_TITLE).collect();
    let t = t.trim().to_string();
    if t.is_empty() { fallback.to_string() } else { t }
}

fn child_by_title(parent: &Path, title: &str, kind: NodeKind) -> Option<PathBuf> {
    child_dirs(parent).into_iter().find(|d| read_node(d).is_some_and(|n| n.kind == kind && n.title == title))
}

/// Removes the notebooks and section groups this run made that hold no section, deepest
/// first. A notebook or group that was already there is never in the list, and one that
/// gained a section is kept: only what this run made, and left empty, goes.
fn remove_empty_created(created: &[(PathBuf, bool)]) {
    let mut paths: Vec<&PathBuf> = created.iter().map(|(path, _)| path).collect();
    paths.sort_by_key(|path| std::cmp::Reverse(path.components().count()));
    for path in paths {
        if path.is_dir() && !holds_section(path, 0) {
            let _ = ops::remove_tree(path);
        }
    }
}

fn holds_section(dir: &Path, depth: usize) -> bool {
    // Past the depth the importer itself makes, keep the folder rather than guess: a
    // linked folder placed there during the run must not be followed for ever.
    if depth > 32 {
        return true;
    }
    // Read the folder directly rather than through `child_dirs`, which hides a folder named
    // `assets`: a section titled "Assets" is kept in exactly such a folder, and would be missed.
    // A folder that cannot be listed is kept too.
    let Ok(entries) = fs::read_dir(dir) else { return true };
    let paths: Vec<PathBuf> = entries.filter_map(|entry| entry.ok().map(|entry| entry.path())).collect();
    // A listing that names an entry twice is torn, and may omit a section: keep the folder.
    let mut seen = std::collections::HashSet::with_capacity(paths.len());
    if !paths.iter().all(|path| seen.insert(path)) {
        return true;
    }
    paths
        .into_iter()
        .filter(|path| path.is_dir())
        .any(|child| read_node(&child).is_some_and(|n| n.kind == NodeKind::Section) || holds_section(&child, depth + 1))
}

struct LoadedToc {
    folders: Vec<String>,
    toc: Toc,
}

fn import_section(
    options: &Options,
    settings: &Settings,
    item: &Planned,
    fallback: &str,
    tocs: &[LoadedToc],
    report: &mut Report,
    created: &mut Vec<(PathBuf, bool)>,
) -> Result<(), String> {
    let data = fs::read(&item.file.path).map_err(|e| format!("cannot read the file: {e}"))?;
    let store = match notecraft_onenote::read(&data) {
        Ok(s) => s,
        Err(OneError::Encrypted) => return Err("password protected".to_string()),
        Err(OneError::NotASection(_)) => return Err("not a OneNote section file".to_string()),
        Err(OneError::Packaged) => return Err(PACKAGED.to_string()),
        Err(OneError::PackagedUnreadable(why)) => return Err(format!("{PACKAGED}: {why}")),
        Err(OneError::TooLarge(_)) => return Err("larger than the importer can read".to_string()),
        Err(e) => return Err(format!("cannot be read: {e}")),
    };
    let section = notecraft_onenote::section(&store);
    let encrypted = store.spaces.iter().filter(|s| s.encrypted).count();
    if section.pages.is_empty() {
        return Err(if encrypted > 0 { "password protected".to_string() } else { "no pages".to_string() });
    }

    // The notebook and its section groups.
    let mut folders = item.file.folders.clone();
    let (notebook_title, notebook_color) = match &options.notebook {
        // One notebook: the source folder is the notebook, so its own table of contents
        // (the one at the top) has the notebook's colour, and every folder is a group.
        Some(title) => (clean_title(title, "Notebook"), notebook_color_for(&[], tocs)),
        None => (
            clean_title(&if folders.is_empty() { fallback.to_string() } else { folders.remove(0) }, "Notebook"),
            notebook_color_for(&item.file.folders, tocs),
        ),
    };
    let notebook = match child_by_title(&options.dest, &notebook_title, NodeKind::Notebook) {
        Some(p) => p,
        None => {
            let made = ops::create_notebook(&options.dest, &notebook_title, Some(options.format), settings).map_err(|e| e.to_string())?;
            created.push((made.clone(), true));
            made
        }
    };
    if read_node(&notebook).is_some_and(|node| node.color.is_none())
        && let Some(color) = notebook_color.and_then(node_color)
    {
        ops::set_color(&notebook, Some(color)).map_err(|e| e.to_string())?;
    }
    let notebook_path = notebook.clone();
    let mut parent = notebook;
    for group in &folders {
        let title = clean_title(group, "Section group");
        parent = match child_by_title(&parent, &title, NodeKind::SectionGroup) {
            Some(p) => p,
            None => {
                let made = ops::create_node(&parent, &title, NodeKind::SectionGroup, None, settings).map_err(|e| e.to_string())?;
                created.push((made.clone(), false));
                made
            }
        };
    }

    // The section itself.
    let mut name = clean_title(&item.file.name, "Section");
    if let Some(label) = &item.version_label {
        name = format!("{name} ({label})");
    }
    // Replace writes the new section beside the old one first, in the old one's place
    // in the order, and moves the old one to the recycle bin only once the replacement
    // is complete. A write failure then costs the replacement, never the original, and
    // a locked protected section reaches the bin still sealed instead of being deleted
    // where it stands. This is the command line's --existing replace; the window always
    // imports into a new notebook, so no section can match there.
    let mut replacing: Option<PathBuf> = None;
    let mut want_order: Option<u32> = None;
    if let Some(existing) = child_by_title(&parent, &name, NodeKind::Section) {
        match options.existing {
            Existing::Skip => return Err("already in the destination".to_string()),
            Existing::Replace => {
                want_order = read_node(&existing).map(|node| node.order);
                replacing = Some(existing);
            }
            Existing::Keep => {}
        }
    }
    let section_dir = match want_order {
        Some(order) => ops::create_node_at(&parent, &name, NodeKind::Section, None, settings, Some(order)),
        None => ops::create_node(&parent, &name, NodeKind::Section, None, settings),
    }
    .map_err(|e| e.to_string())?;
    let raw_section_color = section_color_for(&item.file, store.header.file, tocs).or(section.color);
    let written = (|| -> Result<(), String> {
        if let Some(color) = raw_section_color.and_then(node_color) {
            ops::set_color(&section_dir, Some(color)).map_err(|e| e.to_string())?;
        }
        let file_data = FileData::new(&store, &data, Some(&item.file.path));
        // A section with tags is read by the tag reader when that reader can carry all of it. A
        // section with ink, pictures or files keeps the reader that carries those; if the tag
        // reader fails, the section is written as before.
        let tagged = if section.pages.iter().any(|p| has_ink(&p.ink)) || has_pictures_or_files(&file_data, &section) {
            None
        } else {
            tagged::read(&item.file.path, options.format == PageFormat::Cmgfm).unwrap_or(None)
        };
        match tagged {
            Some(pages) => {
                report.tagged_sections += 1;
                write_tagged_pages(options, settings, &pages, &section_dir, report)
            }
            None => write_pages(options, settings, &file_data, &section, &section_dir, report),
        }
    })();
    if let Err(reason) = written {
        // Remove only the section this run made. The section it was replacing, and any
        // section imported earlier in the run, stays where it was.
        return Err(match ops::delete_node(&options.dest, &section_dir) {
            Ok(_) => reason,
            Err(e) => format!("{reason}; the unfinished section could not be removed from {}: {e}", section_dir.display()),
        });
    }
    if let Some(existing) = &replacing
        && let Err(e) = recycle::delete(&notebook_path, existing)
    {
        // The replacement is complete but the old section could not be moved, for
        // example because it is protected and unlocked. Keep the original as the one
        // section of this name, and say why.
        return Err(match ops::delete_node(&options.dest, &section_dir) {
            Ok(_) => format!("the existing section was kept because it could not be moved to the recycle bin: {e}"),
            Err(remove) => {
                format!(
                    "the existing section could not be moved to the recycle bin: {e}; the replacement also remains at {}: {remove}",
                    section_dir.display()
                )
            }
        });
    }
    if let Some(existing) = &replacing {
        // The replacement was made beside the old section, so its folder took the next
        // free name. Now that the old folder is in the bin, take its name back, so a
        // repeated Replace does not walk the folder name up a number each time. If the
        // name was taken again in the meantime, the replacement simply keeps its own.
        let _ = fs::rename(&section_dir, existing);
    }
    report.sections_imported += 1;
    if section.recovered {
        report.sections_recovered += 1;
    }
    if encrypted > 0 {
        report.skipped.push(Skipped {
            label: format!("{} / {}", item.file.folders.join(" / "), item.file.name),
            reason: format!("{encrypted} password protected pages left out"),
            file: None,
        });
    }
    Ok(())
}

/// Whether a page of `section` has a picture or an embedded file, which the tag reader does not
/// carry yet.
fn has_pictures_or_files(file_data: &FileData<'_>, section: &Section) -> bool {
    section.pages.iter().any(|p| {
        // Counting only: the picture is not written, and a picture the attach refuses counts as lost.
        let mut attach = |_: &str, _: &[u8]| Some(String::new());
        let converted = convert_with_assets(file_data, p, false, &mut attach);
        converted.images + converted.files + converted.loss.unviewable_images > 0
    })
}

fn notebook_color_for(section_folders: &[String], tocs: &[LoadedToc]) -> Option<u32> {
    let notebook_folders = section_folders.first().map(std::slice::from_ref).unwrap_or(&[]);
    tocs.iter().find(|toc| same_folders(&toc.folders, notebook_folders)).and_then(|toc| toc.toc.color)
}

fn section_color_for(file: &discover::SectionFile, identity: notecraft_onenote::Guid, tocs: &[LoadedToc]) -> Option<u32> {
    let filename = file.path.file_name()?.to_string_lossy();
    for toc in tocs.iter().filter(|toc| same_folders(&toc.folders, &file.folders)) {
        for entry in &toc.toc.sections {
            let matches = match entry.identity {
                Some(entry_identity) => entry_identity == identity,
                None => toc_filename_matches(&entry.filename, &filename),
            };
            if matches {
                return entry.color;
            }
        }
    }
    None
}

/// Where the notebook's table of contents puts a section among its siblings, if it lists it.
fn section_order_for(file: &discover::SectionFile, tocs: &[LoadedToc]) -> Option<u64> {
    let filename = file.path.file_name()?.to_string_lossy();
    tocs.iter().filter(|toc| same_folders(&toc.folders, &file.folders)).find_map(|toc| {
        toc.toc.sections.iter().enumerate().find(|(_, entry)| toc_filename_matches(&entry.filename, &filename)).map(|(i, entry)| {
            // The entry's own ordering number when it has one, else its place in the list.
            entry.order.map_or(i as u64, u64::from)
        })
    })
}

fn same_folders(a: &[String], b: &[String]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(left, right)| left.eq_ignore_ascii_case(right))
}

fn toc_filename_matches(toc_name: &str, file_name: &str) -> bool {
    let normalized = toc_name.replace("^M", "+").replace("^J", ",");
    normalized.eq_ignore_ascii_case(file_name)
}

/// Maps OneNote's free-form ARGB values to NoteCraft's named container palette by hue.
/// This is intentionally lossy; alpha is ignored because OneNote section colors commonly
/// store it as zero, and near-neutral colors use NoteCraft's Gray option.
fn node_color(argb: u32) -> Option<notecraft_model::NodeColor> {
    use notecraft_model::NodeColor;

    if argb == u32::MAX {
        return None;
    }
    let rgb = (((argb >> 16) & 0xFF) as u8, ((argb >> 8) & 0xFF) as u8, (argb & 0xFF) as u8);
    let (maximum, minimum) = (rgb.0.max(rgb.1).max(rgb.2), rgb.0.min(rgb.1).min(rgb.2));
    if maximum == 0 || u16::from(maximum - minimum) * 100 / u16::from(maximum) < 18 {
        return Some(NodeColor::Gray);
    }
    let hue = rgb_hue(rgb);
    NodeColor::ALL.into_iter().filter(|color| *color != NodeColor::Gray).min_by_key(|color| hue_distance(hue, rgb_hue(color.rgb(false))))
}

fn rgb_hue(rgb: (u8, u8, u8)) -> i16 {
    let (red, green, blue) = (i32::from(rgb.0), i32::from(rgb.1), i32::from(rgb.2));
    let maximum = red.max(green).max(blue);
    let minimum = red.min(green).min(blue);
    let delta = maximum - minimum;
    if delta == 0 {
        return 0;
    }
    let degrees = if maximum == red {
        60 * (green - blue) / delta
    } else if maximum == green {
        60 * (2 * delta + blue - red) / delta
    } else {
        60 * (4 * delta + red - green) / delta
    };
    degrees.rem_euclid(360) as i16
}

fn hue_distance(left: i16, right: i16) -> u16 {
    let distance = left.abs_diff(right);
    distance.min(360 - distance)
}

fn write_pages(
    options: &Options,
    settings: &Settings,
    file_data: &FileData<'_>,
    section: &Section,
    section_dir: &Path,
    report: &mut Report,
) -> Result<(), String> {
    // The folder each level's latest page lives in; index 0 is the section.
    let mut stack: Vec<PathBuf> = vec![section_dir.to_path_buf()];
    for p in &section.pages {
        if p.blocks.is_empty() && !has_ink(&p.ink) && (p.title.is_empty() || p.title == "Untitled page") {
            report.empty_pages_left += 1;
            continue;
        }
        let level = usize::from(p.level.clamp(1, 3));
        let dir = page_dir(options, settings, &mut stack, section_dir, level, &p.title, report)?;
        write_page(options.format, file_data, p, &dir, report)?;
    }
    Ok(())
}

/// A reader that cannot carry ink would also drop the warnings about incomplete ink.
fn has_ink(ink: &notecraft_onenote::Ink) -> bool {
    !ink.strokes.is_empty() || ink.unread != 0 || ink.cut_short
}

/// What a page says about ink it does not carry: strokes that could not be read or did not
/// fit (`left_out`), and ink the reader stopped short of.
fn ink_notes(ink: &notecraft_onenote::Ink, left_out: usize) -> Vec<String> {
    let mut notes = Vec::new();
    let missing = ink.unread + left_out;
    if missing > 0 {
        notes.push(format!("[OneNote import: {missing} pen strokes or drawings on this page were not imported.]"));
    }
    if ink.cut_short {
        // The page nests deeper, or holds more, than the reader follows: ink past that point
        // was not looked at, so how much is missing, if any, is not known.
        notes
            .push("[OneNote import: this page is too deeply nested or too large to read whole. Some pen strokes or drawings may be missing.]".into());
    }
    notes
}

/// The pages of a section read by the tag reader, written the same way as [`write_pages`].
fn write_tagged_pages(
    options: &Options,
    settings: &Settings,
    pages: &[tagged::TaggedPage],
    section_dir: &Path,
    report: &mut Report,
) -> Result<(), String> {
    let mut stack: Vec<PathBuf> = vec![section_dir.to_path_buf()];
    for p in pages {
        if p.blocks.is_empty() && (p.title.is_empty() || p.title == "Untitled page") {
            report.empty_pages_left += 1;
            continue;
        }
        let level = usize::try_from(p.level.clamp(1, 3)).unwrap_or(1);
        let dir = page_dir(options, settings, &mut stack, section_dir, level, &p.title, report)?;
        // A tagged page is marked right to left the same way an untagged one is.
        let rtl = reads_right_to_left(&p.title, &p.blocks);
        let body = match options.format {
            PageFormat::Html => blocks_to_html(&p.blocks),
            PageFormat::Cmgfm => blocks_to_markdown(&p.blocks),
        };
        page::save_body(&dir, &body).map_err(|e| e.to_string())?;
        if rtl {
            page::set_direction(&dir, Some(Dir::Rtl)).map_err(|e| e.to_string())?;
            report.rtl_pages += 1;
        }
        report.tagged_pages += 1;
        report.tables += p.blocks.iter().filter(|b| matches!(b, Block::Table { .. })).count();
    }
    Ok(())
}

/// Makes the folder of a page at `level` under the page above it, and records it in `stack`.
fn page_dir(
    options: &Options,
    settings: &Settings,
    stack: &mut Vec<PathBuf>,
    section_dir: &Path,
    level: usize,
    title: &str,
    report: &mut Report,
) -> Result<PathBuf, String> {
    let parent = stack.get(level - 1).or_else(|| stack.last()).cloned().unwrap_or_else(|| section_dir.to_path_buf());
    let title = clean_title(title, "Untitled page");
    let dir = ops::create_node(&parent, &title, NodeKind::Page, Some(options.format), settings).map_err(|e| e.to_string())?;
    stack.truncate(level);
    stack.push(dir.clone());
    report.pages += 1;
    if level > 1 {
        report.subpages += 1;
    }
    report.deepest = report.deepest.max(level);
    Ok(dir)
}

fn write_page(format: PageFormat, file_data: &FileData<'_>, p: &Page, dir: &Path, report: &mut Report) -> Result<(), String> {
    let mut attach = |name: &str, bytes: &[u8]| assets::attach_bytes(dir, name, bytes).ok();
    let mut converted = convert_with_assets(file_data, p, format == PageFormat::Cmgfm, &mut attach);
    // The page's own words decide its direction, not the notes in English this adds to it.
    let rtl = reads_right_to_left(&p.title, &converted.blocks);
    let written = ink::drawing(&p.ink);
    let left_out = written.as_ref().map_or(0, |w| w.left_out);
    let missing = p.ink.unread + left_out;
    let mut notes = ink_notes(&p.ink, left_out);
    if converted.boxes.is_none() && !converted.blocks.is_empty() && written.as_ref().is_some_and(|ink| ink.strokes > 0) {
        notes.push("The original OneNote layout could not be kept. The imported pen strokes may not line up with the page content.".into());
    }
    for note in notes {
        // Said on the page itself, so nobody takes it for whole.
        add_block(&mut converted, Block::Paragraph(vec![Span { text: note, italic: true, ..Span::default() }], Vec::new()));
    }
    if let Some(written) = written.as_ref().filter(|w| w.strokes > 0) {
        fs::write(dir.join(INK_FILE), &written.svg).map_err(|e| format!("could not write a page's ink: {e}"))?;
        if let Some(original) = ink::original(&p.ink) {
            fs::write(dir.join(ORIGINAL_FILE), original).map_err(|e| format!("could not write a page's original ink: {e}"))?;
        }
        add_block(&mut converted, Block::Image { alt: "Ink".into(), src: INK_FILE.into(), width: None, height: None, emoji: Vec::new() });
        report.ink_pages += 1;
        report.ink_strokes += written.strokes;
    }
    let body = boxes::write(format, &converted.blocks, converted.boxes.as_deref());
    page::save_body(dir, &body).map_err(|e| e.to_string())?;
    if rtl {
        page::set_direction(dir, Some(Dir::Rtl)).map_err(|e| e.to_string())?;
        report.rtl_pages += 1;
    }
    report.images += converted.images;
    report.files += converted.files;
    report.tables += converted.tables;
    report.loss.add(converted.loss);
    report.loss.missing_ink += missing;
    Ok(())
}

/// The name NoteCraft gives a page's ink.
const INK_FILE: &str = "ink.svg";
/// The page's strokes as OneNote read them (RFC 0003).
const ORIGINAL_FILE: &str = "ink-original.json";

/// Puts a block at the end of a page, in its last box if it has boxes.
fn add_block(converted: &mut convert::Converted, block: Block) {
    converted.blocks.push(block);
    if let Some(last) = converted.boxes.as_mut().and_then(|b| b.last_mut()) {
        last.blocks += 1;
    }
}

/// Whether most of a page's paragraphs read right to left, which is how the page is marked.
/// Each paragraph decides by its first strong letter; the title counts as one more.
pub(crate) fn reads_right_to_left(title: &str, blocks: &[Block]) -> bool {
    let (mut rtl, mut all) = (0usize, 0usize);
    let mut count = |text: &str| {
        if text.chars().any(char::is_alphabetic) {
            all += 1;
            if direction(text) == Dir::Rtl {
                rtl += 1;
            }
        }
    };
    count(title);
    for b in blocks {
        match b {
            Block::Paragraph(spans, _) | Block::Quote(spans, _) | Block::Heading { spans, .. } | Block::Item { spans, .. } => {
                count(&spans.iter().map(|s| s.text.as_str()).collect::<String>())
            }
            _ => {}
        }
    }
    all > 0 && rtl * 2 > all
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_onenote::testing::OneNote;
    use notecraft_store::testing::TempDir;
    use notecraft_store::tree::load_tree;

    fn section_file(root: &Path, folders: &[&str], file: &str, one: OneNote) {
        let mut dir = root.to_path_buf();
        for f in folders {
            dir.push(f);
        }
        fs::create_dir_all(&dir).expect("dir");
        fs::write(dir.join(file), one.finish()).expect("write");
    }

    fn quiet(_: &Event) {}

    #[test]
    fn imported_colors_map_to_the_named_palette_and_ignore_undefined_values() {
        for color in notecraft_model::NodeColor::ALL {
            if color == notecraft_model::NodeColor::Gray {
                continue;
            }
            let (red, green, blue) = color.rgb(false);
            let argb = (u32::from(red) << 16) | (u32::from(green) << 8) | u32::from(blue);
            assert_eq!(node_color(argb), Some(color), "{color:?}");
        }
        assert_eq!(node_color(0x0080_8080), Some(notecraft_model::NodeColor::Gray));
        assert_eq!(node_color(u32::MAX), None);
    }

    fn sample(src: &Path) {
        let mut one = OneNote::new();
        one.page("Start", 1, &[OneNote::line("hello"), OneNote::styled("bold words", true, false)]);
        one.page("Child", 2, &[OneNote::line("child text")]);
        one.page("Grandchild", 3, &[OneNote::line("deep")]);
        one.page("Second", 1, &[OneNote::line("again")]);
        section_file(src, &["Work", "Projects"], "Plan (On 1-2-2024).one", one);
        // An older copy of the same section that must lose.
        section_file(src, &["Work", "Projects"], "Plan (On 1-1-2023).one", OneNote::new().with_page("Old", &[OneNote::line("old")]));
        section_file(src, &["Work"], "Loose.one", OneNote::new().with_page("Only", &[OneNote::line("x")]));
    }

    #[test]
    fn a_folder_of_sections_becomes_notebooks_groups_sections_and_nested_pages() {
        let t = TempDir::new("import-tree");
        let (src, dest) = (t.path().join("src"), t.path().join("dest"));
        sample(&src);
        let report = run(&Options::new(&src, &dest), &mut quiet).expect("import");
        assert_eq!((report.sections_planned, report.sections_imported, report.pages, report.subpages, report.deepest), (2, 2, 5, 2, 3), "{report}");
        assert_eq!(report.older_copies_left, 1);
        let tree = load_tree(&dest.join("work")).expect("the notebook");
        let text = format!("{tree:?}");
        for want in ["Work", "Projects", "Plan", "Start", "Child", "Grandchild", "Second", "Loose"] {
            assert!(text.contains(want), "{want} is in the tree: {text}");
        }
        assert!(!text.contains("Old"), "the older copy was left out");
    }

    /// Sections come in the order the notebook's table of contents gives, not by name.
    #[test]
    fn sections_keep_the_order_the_notebook_gave_them() {
        let t = TempDir::new("import-order");
        let (src, dest) = (t.path().join("Life"), t.path().join("dest"));
        for name in ["Zebra", "Apple", "Mango", "Unlisted"] {
            section_file(&src, &[], &format!("{name}.one"), OneNote::new().with_page(name, &[OneNote::line("x")]));
        }
        let toc = notecraft_onenote::testing::Toc::new()
            .section_without_identity("Zebra.one", None)
            .section_without_identity("Mango.one", None)
            .section_without_identity("Apple.one", None)
            .finish();
        fs::write(src.join("Open Notebook.onetoc2"), toc).expect("toc");
        let mut o = Options::new(&src, &dest);
        o.notebook = Some("Life".to_string());
        run(&o, &mut quiet).expect("import");
        let notebook = child_by_title(&dest, "Life", NodeKind::Notebook).expect("notebook");
        let order: Vec<String> = child_dirs(&notebook).iter().filter_map(|d| read_node(d)).map(|n| n.title).collect();
        assert_eq!(order, ["Zebra", "Mango", "Apple", "Unlisted"]);
    }

    #[test]
    fn sub_pages_nest_by_level_to_any_depth_the_file_has() {
        let t = TempDir::new("import-nest");
        let (src, dest) = (t.path().join("src"), t.path().join("dest"));
        sample(&src);
        run(&Options::new(&src, &dest), &mut quiet).expect("import");
        let start = dest.join("work").join("projects").join("plan").join("start");
        let child = start.join("child");
        assert!(child.join("index.html").is_file(), "the child page is a folder inside its parent");
        assert!(child.join("grandchild").join("index.html").is_file());
        assert!(
            dest.join("work").join("projects").join("plan").join("second").join("index.html").is_file(),
            "a page after the sub-pages is a sibling again"
        );
    }

    #[test]
    fn text_and_marks_reach_the_page_in_both_formats() {
        for (format, file, want) in [(PageFormat::Html, "index.html", "<b>bold words</b>"), (PageFormat::Cmgfm, "index.md", "**bold words**")] {
            let t = TempDir::new("import-format");
            let (src, dest) = (t.path().join("src"), t.path().join("dest"));
            sample(&src);
            let mut o = Options::new(&src, &dest);
            o.format = format;
            run(&o, &mut quiet).expect("import");
            let page = fs::read_to_string(dest.join("work").join("projects").join("plan").join("start").join(file)).expect("page");
            assert!(page.contains("hello") && page.contains(want), "{format:?}: {page}");
        }
    }

    // Build real .one section bytes from synthetic payloads in an isolated temporary folder.
    #[test]
    fn synthetic_images_and_attachments_survive_import_in_both_page_formats() {
        let png = include_bytes!("../tests/fixtures/synthetic-pixel.png");
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"><path d="M0 0L2 2" stroke="#000"/></svg>"##;
        let document = b"synthetic attachment bytes";

        for (format, page_file) in [(PageFormat::Html, "index.html"), (PageFormat::Cmgfm, "index.md")] {
            let t = TempDir::new("import-synthetic-assets");
            let (src, dest) = (t.path().join("src"), t.path().join("dest"));
            let mut one = OneNote::new();
            one.page_with_attachments(
                "Assets",
                1,
                &[OneNote::line("Synthetic assets stay attached")],
                &[
                    OneNote::picture("sample.png", "Synthetic raster", "png", png),
                    OneNote::picture("sample.svg", "Synthetic vector sketch", "svg", svg),
                    OneNote::picture_without_data("missing.png", "Missing synthetic image", "png"),
                    OneNote::file("sample.txt", "txt", document),
                ],
            );
            section_file(&src, &["Work"], "Assets.one", one);
            fs::write(src.join("Work").join("Broken.one"), b"synthetic damaged section").expect("write damaged synthetic section");

            let mut options = Options::new(&src, &dest);
            options.format = format;
            let report = run(&options, &mut quiet).expect("import synthetic section");
            assert_eq!((report.sections_imported, report.skipped.len()), (1, 1), "{report}");
            assert_eq!((report.images, report.files, report.loss.missing_data), (2, 1, 1), "{report}");

            let page_dir = dest.join("work").join("assets").join("assets");
            let page = fs::read_to_string(page_dir.join(page_file)).expect("imported page");
            assert!(page.contains("Synthetic assets stay attached"), "{page}");
            assert!(page.contains("sample.png") && page.contains("sample.svg") && page.contains("sample.txt"), "{page}");
            assert!(!page.contains("missing.png"), "a picture with missing data is not linked: {page}");
            assert_eq!(fs::read(page_dir.join("assets").join("sample.png")).expect("PNG asset"), png);
            assert_eq!(fs::read(page_dir.join("assets").join("sample.svg")).expect("SVG asset"), svg);
            assert_eq!(fs::read(page_dir.join("assets").join("sample.txt")).expect("file asset"), document);
        }
    }

    #[test]
    fn running_twice_changes_nothing_and_replace_starts_over() {
        let t = TempDir::new("import-twice");
        let (src, dest) = (t.path().join("src"), t.path().join("dest"));
        sample(&src);
        let first = run(&Options::new(&src, &dest), &mut quiet).expect("first");
        let again = run(&Options::new(&src, &dest), &mut quiet).expect("again");
        assert_eq!((first.pages, again.pages, again.sections_imported), (5, 0, 0), "{again}");
        assert_eq!(again.skipped.len(), 2);
        let mut o = Options::new(&src, &dest);
        o.existing = Existing::Replace;
        let replaced = run(&o, &mut quiet).expect("replace");
        assert_eq!(replaced.pages, 5);
        assert_eq!(load_tree(&dest.join("work")).map(|n| format!("{n:?}").matches("Start").count()), Some(1), "no duplicate page");
    }

    /// Replace writes the new section first and moves the old one, with the edits made
    /// since it was imported, to the notebook recycle bin. One section of the name stays.
    #[test]
    fn replace_moves_the_old_section_to_the_recycle_bin() {
        let t = TempDir::new("import-replace-bin");
        let (src, dest) = (t.path().join("src"), t.path().join("dest"));
        sample(&src);
        run(&Options::new(&src, &dest), &mut quiet).expect("first");
        let notebook = dest.join("work");
        let projects = notebook.join("projects");
        let start = projects.join("plan").join("start").join("index.html");
        let edited = format!("{}<p>user edit</p>", fs::read_to_string(&start).expect("page"));
        fs::write(&start, edited).expect("edit");
        let mut o = Options::new(&src, &dest);
        o.existing = Existing::Replace;
        let replaced = run(&o, &mut quiet).expect("replace");
        assert_eq!((replaced.sections_imported, replaced.pages), (2, 5), "{replaced}");
        let plans = child_dirs(&projects).iter().filter(|d| read_node(d).is_some_and(|n| n.title == "Plan")).count();
        assert_eq!(plans, 1, "one Plan section in the notebook");
        let body = fs::read_to_string(projects.join("plan").join("start").join("index.html")).expect("new page");
        assert!(body.contains("hello") && !body.contains("user edit"), "{body}");
        let binned = recycle::list(&notebook).expect("recycle bin");
        assert!(binned.iter().any(|item| item.title == "Plan"), "{binned:?}");
        let kept: Vec<String> = walk(&notebook.join(".notecraft").join("recycle-bin"))
            .iter()
            .filter(|p| p.file_name().is_some_and(|n| n == "index.html"))
            .filter_map(|p| fs::read_to_string(p).ok())
            .collect();
        assert!(kept.iter().any(|body| body.contains("user edit")), "the edited original is in the bin: {kept:?}");
    }

    /// A locked protected section that Replace matches is moved to the recycle bin still
    /// sealed, not deleted where it stands.
    #[test]
    fn replace_moves_a_locked_protected_section_to_the_bin_still_sealed() {
        let t = TempDir::new("import-replace-locked");
        let (src, dest) = (t.path().join("src"), t.path().join("dest"));
        sample(&src);
        run(&Options::new(&src, &dest), &mut quiet).expect("first");
        let notebook = dest.join("work");
        let plan = notebook.join("projects").join("plan");
        notecraft_store::protect::protect(&plan, "correct horse").expect("protect and lock");
        assert!(plan.join(notecraft_store::protect::SEALED).is_file());
        let mut o = Options::new(&src, &dest);
        o.existing = Existing::Replace;
        let replaced = run(&o, &mut quiet).expect("replace");
        assert_eq!(replaced.sections_imported, 2, "{replaced}");
        assert!(notebook.join("projects").join("plan").join("start").join("index.html").is_file(), "the replacement is in place");
        let sealed_in_bin = walk(&notebook.join(".notecraft").join("recycle-bin"))
            .iter()
            .any(|p| p.file_name().is_some_and(|n| n == notecraft_store::protect::SEALED));
        assert!(sealed_in_bin, "the sealed file reached the recycle bin");
    }

    /// A Replace that cannot write the replacement leaves the original section, edits
    /// and all, and counts nothing as imported.
    #[cfg(unix)]
    #[test]
    fn a_replace_that_cannot_write_keeps_the_original_section() {
        use std::os::unix::fs::PermissionsExt;
        let t = TempDir::new("import-replace-readonly");
        let (src, dest) = (t.path().join("src"), t.path().join("dest"));
        sample(&src);
        run(&Options::new(&src, &dest), &mut quiet).expect("first");
        let notebook = dest.join("work");
        let projects = notebook.join("projects");
        let start = projects.join("plan").join("start").join("index.html");
        let edited = format!("{}<p>user edit</p>", fs::read_to_string(&start).expect("page"));
        fs::write(&start, edited).expect("edit");
        for dir in [&notebook, &projects] {
            fs::set_permissions(dir, fs::Permissions::from_mode(0o500)).expect("read only");
        }
        let mut o = Options::new(&src, &dest);
        o.existing = Existing::Replace;
        let report = run(&o, &mut quiet).expect("the run reports its skips");
        for dir in [&notebook, &projects] {
            fs::set_permissions(dir, fs::Permissions::from_mode(0o755)).expect("writable again");
        }
        assert_eq!((report.sections_imported, report.pages, report.skipped.len()), (0, 0, 2), "{report}");
        let body = fs::read_to_string(&start).expect("the original page");
        assert!(body.contains("user edit"), "the original edit survived: {body}");
        let plans = child_dirs(&projects).iter().filter(|d| read_node(d).is_some_and(|n| n.title == "Plan")).count();
        assert_eq!(plans, 1, "one Plan section, the original");
    }

    /// A fresh import whose writes fail leaves no notebook folder behind, and the report
    /// does not claim pages from sections that never arrived.
    #[cfg(unix)]
    #[test]
    fn a_failed_fresh_import_leaves_no_notebook_and_counts_no_pages() {
        use std::os::unix::fs::PermissionsExt;
        let t = TempDir::new("import-fresh-readonly");
        let (src, dest) = (t.path().join("src"), t.path().join("dest"));
        sample(&src);
        fs::create_dir_all(&dest).expect("dest");
        fs::set_permissions(&dest, fs::Permissions::from_mode(0o500)).expect("read only");
        let report = run(&Options::new(&src, &dest), &mut quiet).expect("the run reports its skips");
        fs::set_permissions(&dest, fs::Permissions::from_mode(0o755)).expect("writable again");
        assert_eq!((report.notebooks_made, report.sections_imported, report.pages), (0, 0, 0), "{report}");
        assert_eq!(fs::read_dir(&dest).expect("dest").count(), 0, "no partial notebook remains");
    }

    /// Only what this run made, and left holding no section, is removed at the end: a
    /// notebook that gained a section and a notebook that was already there both stay.
    #[test]
    fn a_notebook_or_group_this_run_made_and_left_empty_is_removed() {
        let t = TempDir::new("import-cleanup-created");
        let settings = Settings::at(t.path().join("settings.toml"));
        let made = ops::create_notebook(t.path(), "Made", None, &settings).expect("notebook");
        let group = ops::create_node(&made, "Group", NodeKind::SectionGroup, None, &settings).expect("group");
        let kept = ops::create_notebook(t.path(), "Kept", None, &settings).expect("notebook");
        let section = ops::create_node(&kept, "Section", NodeKind::Section, None, &settings).expect("section");
        let already = ops::create_notebook(t.path(), "Already there", None, &settings).expect("notebook");
        remove_empty_created(&[(made.clone(), true), (group, false), (kept.clone(), true)]);
        assert!(!made.exists(), "the empty notebook this run made is gone");
        assert!(section.is_dir(), "a notebook that gained a section is kept");
        assert!(already.is_dir(), "a notebook that was already there is kept");
    }

    #[test]
    fn a_dry_run_writes_nothing_and_all_versions_adds_the_older_copy() {
        let t = TempDir::new("import-dry");
        let (src, dest) = (t.path().join("src"), t.path().join("dest"));
        sample(&src);
        let mut o = Options::new(&src, &dest);
        o.dry_run = true;
        let r = run(&o, &mut quiet).expect("dry");
        assert_eq!(r.sections_planned, 2);
        assert!(!dest.exists(), "nothing was written");
        o.dry_run = false;
        o.all_versions = true;
        let r = run(&o, &mut quiet).expect("all");
        assert_eq!(r.sections_imported, 3, "{r}");
        assert!(format!("{:?}", load_tree(&dest.join("work"))).contains("Plan (2023-01-01)"));
    }

    #[test]
    fn a_damaged_file_costs_that_file_and_the_run_goes_on() {
        let t = TempDir::new("import-bad");
        let (src, dest) = (t.path().join("src"), t.path().join("dest"));
        sample(&src);
        fs::write(src.join("Work").join("Broken.one"), b"this is not a section file at all, only text").expect("write");
        let r = run(&Options::new(&src, &dest), &mut quiet).expect("import");
        assert_eq!(r.sections_imported, 2);
        assert!(r.skipped.iter().any(|s| s.label.contains("Broken")), "{r}");
    }

    #[test]
    fn a_single_file_and_the_only_filter_work() {
        let t = TempDir::new("import-one");
        let (src, dest) = (t.path().join("src"), t.path().join("dest"));
        sample(&src);
        let r = run(&Options::new(src.join("Work").join("Loose.one"), &dest), &mut quiet).expect("one file");
        assert_eq!((r.sections_imported, r.pages), (1, 1));
        let mut o = Options::new(&src, t.path().join("dest2"));
        o.only = vec!["projects".into()];
        assert_eq!(run(&o, &mut quiet).expect("only").sections_imported, 1);
    }

    #[test]
    fn a_page_in_arabic_is_marked_right_to_left() {
        let t = TempDir::new("import-rtl");
        let (src, dest) = (t.path().join("src"), t.path().join("dest"));
        section_file(&src, &["دفتر"], "قسم.one", OneNote::new().with_page("صفحة", &[OneNote::line("مرحبا بالعالم"), OneNote::line("نص آخر")]));
        let r = run(&Options::new(&src, &dest), &mut quiet).expect("import");
        assert_eq!((r.pages, r.rtl_pages), (1, 1), "{r}");
        let page = child_dirs(&dest).first().and_then(|d| load_tree(d)).map(|n| format!("{n:?}")).unwrap_or_default();
        assert!(page.contains("دفتر") && page.contains("صفحة"), "the names kept their letters: {page}");
    }

    /// A page read by the tag reader is marked right to left, and counted, the same
    /// way a page from the other reader is.
    #[test]
    fn a_tagged_page_in_arabic_is_marked_right_to_left() {
        for format in [PageFormat::Html, PageFormat::Cmgfm] {
            let t = TempDir::new("import-tagged-rtl");
            let settings = Settings::at(t.path().join("settings.toml"));
            let notebook = ops::create_notebook(t.path(), "Book", Some(format), &settings).expect("notebook");
            let section = ops::create_node(&notebook, "Section", NodeKind::Section, None, &settings).expect("section");
            let pages = vec![tagged::TaggedPage {
                title: "صفحة".into(),
                level: 1,
                blocks: vec![Block::Paragraph(vec![Span { text: "مرحبا بالعالم".into(), ..Span::default() }], Vec::new())],
            }];
            let mut options = Options::new(t.path(), t.path());
            options.format = format;
            let mut report = Report::default();
            write_tagged_pages(&options, &settings, &pages, &section, &mut report).expect("write tagged pages");
            assert_eq!((report.tagged_pages, report.rtl_pages), (1, 1), "{format:?}: {report}");
            let dir = child_dirs(&section).into_iter().next().expect("the page folder");
            assert_eq!(page::direction(&dir).expect("direction"), Some(Dir::Rtl), "{format:?}");
        }
    }

    /// The notes the import adds in English about missing ink do not outvote a page's own
    /// right-to-left words.
    #[test]
    fn notes_about_missing_ink_leave_a_right_to_left_page_right_to_left() {
        use notecraft_onenote::testing::Pen;
        let t = TempDir::new("import-rtl-ink");
        let (src, dest) = (t.path().join("src"), t.path().join("dest"));
        let mut one = OneNote::new();
        one.page_with_ink("رسم", &[], Pen { damaged: 1, ..Pen::default() }, &[&[(0, 0, 0)]]);
        section_file(&src, &["دفتر"], "قسم.one", one);
        let r = run(&Options::new(&src, &dest), &mut quiet).expect("import");
        assert_eq!((r.pages, r.rtl_pages, r.loss.missing_ink), (1, 1, 1), "{r}");
    }

    /// Every page body under `dir`, read in both page formats' file names.
    fn page_bodies(dir: &Path, out: &mut Vec<String>) {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.file_name().is_some_and(|n| n == ".notecraft") {
                // Version history: earlier copies of the same pages, not the pages themselves.
                continue;
            }
            if path.is_dir() {
                page_bodies(&path, out);
            } else if matches!(path.file_name().and_then(|n| n.to_str()), Some("index.md" | "index.html")) {
                out.extend(fs::read_to_string(&path));
            }
        }
    }

    #[test]
    fn a_section_with_tags_keeps_its_tags_to_do_boxes_and_fonts_in_both_formats() {
        let t = TempDir::new("import-tags");
        let src = t.path().join("src");
        fs::create_dir_all(&src).expect("src");
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tags/tags-and-todo.one");
        fs::copy(&fixture, src.join("tags-and-todo.one")).expect("copy the fixture");
        for (format, dir, open, done) in [(PageFormat::Html, "html", "&#9744;", "&#9745;"), (PageFormat::Cmgfm, "cmgfm", "- [ ]", "- [x]")] {
            let dest = t.path().join(dir);
            let mut options = Options::new(&src, &dest);
            options.format = format;
            let report = run(&options, &mut quiet).expect("import");
            assert_eq!(report.tagged_sections, 1);
            let mut bodies = Vec::new();
            page_bodies(&dest, &mut bodies);
            let body = bodies.join("\n");
            let same_font = |text: &str| format!("<span style=\"font-family: Aptos; font-size: 11pt\">{text}</span>");
            for (prefix, text) in [(open, "Todo"), (done, "Done"), ("#important", "Important"), ("Movie to see:", "Movie")] {
                assert!(body.contains(&format!("{prefix} {}", same_font(text))), "{body}");
            }
        }
    }

    /// Issue #575: the imported tags are found by Find Tags in both page formats: the To Do pair
    /// with its ticks, and a built-in tag by its own tag.
    #[test]
    fn imported_tags_are_found_by_find_tags_in_both_formats() {
        for format in [PageFormat::Html, PageFormat::Cmgfm] {
            let t = TempDir::new("import-tags-found");
            let (src, dest) = (t.path().join("src"), t.path().join("dest"));
            fs::create_dir_all(&src).expect("src");
            let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tags/tags-and-todo.one");
            fs::copy(&fixture, src.join("tags-and-todo.one")).expect("copy the fixture");
            let mut options = Options::new(&src, &dest);
            options.format = format;
            run(&options, &mut quiet).expect("import");
            let found = notecraft_store::tags::find(std::slice::from_ref(&dest), false, notecraft_store::tags::MAX);
            let lines: Vec<(notecraft_model::Tag, String, Option<bool>)> = found.into_iter().map(|t| (t.tag, t.text, t.done)).collect();
            for (tag, text, done) in [
                (notecraft_model::Tag::ToDo, "Todo", Some(false)),
                (notecraft_model::Tag::ToDo, "Done", Some(true)),
                (notecraft_model::Tag::Important, "Important", None),
            ] {
                assert!(lines.iter().any(|(t, w, d)| *t == tag && w == text && *d == done), "{format:?}: {tag:?} {text} in {lines:?}");
            }
        }
    }

    #[test]
    fn a_section_without_tags_is_not_read_by_the_tag_reader() {
        // A section the tag reader cannot read, or reads without tags, is left to the other reader.
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/synthetic/formatted-text.one");
        assert!(!matches!(tagged::read(&fixture, false), Ok(Some(_))));
    }

    #[test]
    fn titles_are_made_acceptable_without_losing_their_words() {
        assert_eq!(clean_title("  a\tb\nc  ", "x"), "a b c");
        assert_eq!(clean_title("\u{7}", "fallback"), "fallback");
        assert_eq!(clean_title(&"y".repeat(500), "x").chars().count(), ops::MAX_TITLE);
    }

    /// The tag reader does not carry ink, so a section with any ink, even ink that could not be
    /// read, stays with the reader that brings it over or says what it left out.
    #[test]
    fn a_section_with_ink_keeps_the_reader_that_carries_ink() {
        use notecraft_onenote::testing::Pen;
        let section_of = |one: OneNote| {
            let data = one.finish();
            notecraft_onenote::section(&notecraft_onenote::read(&data).expect("read"))
        };
        let mut words = OneNote::new();
        words.page("Words", 1, &[OneNote::line("no ink here")]);
        assert!(!section_of(words).pages.iter().any(|p| has_ink(&p.ink)));
        let mut drawn = OneNote::new();
        drawn.page_with_ink("Drawn", &[OneNote::line("beside")], Pen::default(), &[&[(1270, 2540, 0)]]);
        assert!(section_of(drawn).pages.iter().any(|p| has_ink(&p.ink)));
        let mut unreadable = OneNote::new();
        unreadable.page_with_ink("Damaged", &[], Pen { damaged: 1, ..Pen::default() }, &[&[(0, 0, 0)]]);
        assert!(section_of(unreadable).pages.iter().any(|p| has_ink(&p.ink)));
    }

    #[test]
    fn ink_alone_and_ink_beside_words_arrive_in_both_page_formats() {
        use notecraft_onenote::testing::Pen;
        for format in [PageFormat::Html, PageFormat::Cmgfm] {
            let temp = TempDir::new("import-ink");
            let (src, dest) = (temp.path().join("src"), temp.path().join("dest"));
            fs::create_dir_all(&dest).expect("dest");
            let mut one = OneNote::new();
            let pen = Pen { colour: Some(0x0025_12E7), width: 127.0, ..Pen::default() };
            one.page_with_ink("Drawing", &[], pen.clone(), &[&[(1270, 2540, 0), (5080, 2540, 0)]]);
            one.page_with_ink("Mixed", &[OneNote::line("beside the ink")], Pen { damaged: 1, ..pen }, &[&[(0, 0, 0)], &[(1270, 1270, 0)]]);
            section_file(&src, &["Work"], "Ink.one", one);
            let mut options = Options::new(&src, &dest);
            options.format = format;
            let report = run(&options, &mut quiet).expect("import");
            assert_eq!((report.pages, report.ink_pages, report.ink_strokes, report.loss.missing_ink), (2, 2, 2, 1), "{report}");
            let pages: Vec<PathBuf> = walk(&dest).into_iter().filter(|p| p.file_name().is_some_and(|n| n == "ink.svg")).collect();
            assert_eq!(pages.len(), 2, "{pages:?}");
            for ink in pages {
                let dir = ink.parent().expect("a page folder");
                let (drawing, lost) = notecraft_ink::svg::read(&fs::read_to_string(&ink).expect("ink")).expect("our ink");
                assert_eq!((drawing.strokes.len(), lost), (1, 0));
                let body: String = walk(dir)
                    .iter()
                    .filter(|p| p.extension().is_some_and(|e| e == "html" || e == "md"))
                    .filter_map(|p| fs::read_to_string(p).ok())
                    .collect();
                assert!(body.contains("ink.svg"), "{body}");
                if body.contains("beside the ink") {
                    assert!(body.contains("were not imported"), "{body}");
                }
            }
        }
    }

    #[test]
    fn an_imported_ink_page_says_when_its_original_layout_could_not_be_kept() {
        use notecraft_onenote::testing::Pen;
        let mut one = OneNote::new();
        one.page_with_ink("Ink notes", &[OneNote::line("Label under the ink")], Pen::default(), &[&[(1270, 2540, 0), (5080, 2540, 0)]]);
        let data = one.finish();
        let store = notecraft_onenote::read(&data).expect("read section");
        let mut section = notecraft_onenote::section(&store);
        let source = section.pages.first_mut().expect("page");
        assert!(!source.places.is_empty(), "the source normally has placed content");
        let file_data = FileData::new(&store, &data, None);
        let tmp = TempDir::new("ink-layout-notice");
        let settings = Settings::at(tmp.path().join("settings.toml"));
        let notebook = ops::create_notebook(tmp.path(), "Imported", None, &settings).expect("notebook");
        let section = ops::create_node(&notebook, "Ink", NodeKind::Section, None, &settings).expect("section");

        for keeps_layout in [true, false] {
            if !keeps_layout {
                // Model a reader that returned the text and strokes but has no placement metadata.
                source.places.clear();
            }
            for format in [PageFormat::Html, PageFormat::Cmgfm] {
                let title = format!("Ink {format:?} {keeps_layout}");
                let dir = ops::create_node(&section, &title, NodeKind::Page, Some(format), &settings).expect("page");
                let mut report = Report::default();
                write_page(format, &file_data, source, &dir, &mut report).expect("write imported page");
                let saved = page::load_page(&dir).expect("imported page");
                assert!(saved.body.contains("Label under the ink"), "the page text stayed");
                assert_eq!(saved.body.contains("strokes may not line up"), !keeps_layout, "{format:?}: {}", saved.body);
                let svg = fs::read_to_string(dir.join(INK_FILE)).expect("the ink stayed");
                let (drawing, lost) = notecraft_ink::svg::read(&svg).expect("read the saved ink");
                assert_eq!((drawing.strokes.len(), lost), (1, 0));
                assert!(drawing.bounds().is_some_and(|(x, y, _, _)| x > 30.0 && y > 60.0), "the ink kept its position");
            }
        }
    }

    /// A page whose ink the reader stopped short of says on the page that some may be missing,
    /// beside any count of strokes it could not read.
    #[test]
    fn a_page_read_short_says_ink_may_be_missing() {
        let short = notecraft_onenote::Ink { cut_short: true, ..Default::default() };
        let notes = ink_notes(&short, 0);
        assert_eq!(notes.len(), 1);
        assert!(notes.iter().all(|n| n.contains("may be missing")), "{notes:?}");
        let both = notecraft_onenote::Ink { unread: 2, cut_short: true, ..Default::default() };
        let notes = ink_notes(&both, 1);
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert!(notes.iter().any(|n| n.contains("3 pen strokes")), "{notes:?}");
        assert!(ink_notes(&notecraft_onenote::Ink::default(), 0).is_empty());
    }

    fn walk(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for entry in fs::read_dir(dir).expect("a folder").flatten() {
            if entry.path().is_dir() {
                out.extend(walk(&entry.path()));
            } else {
                out.push(entry.path());
            }
        }
        out
    }
}
