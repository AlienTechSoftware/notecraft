//! Obsidian vault importer (layer L3).
//!
//! An Obsidian vault is a folder of `.md` notes, with pictures and other files beside them. The
//! vault becomes one notebook: a folder of notes becomes a section, a folder of folders a section
//! group, and each note a page. The vault is only ever read.
//!
//! ```text
//! walk  ->  plan  ->  make the folders  ->  write each page  ->  report
//! ```
//!
//! Every page folder is made before any page is written, so a `[[wikilink]]` can be turned into a
//! relative link to the page folder it names (`../other-page/`, see `docs/folder-format.md`).
//! Obsidian's own syntax is turned into standard Markdown first, with the targets it names left
//! as placeholders; the Markdown reader then parses the note, and the placeholders and relative
//! paths in its links and pictures are replaced with page links and attachments.

use crate::{Existing, Skipped, child_by_title, clean_title, reads_right_to_left};
use notecraft_formats::markdown::{self, Block, Span};
use notecraft_formats::render::{blocks_to_html, blocks_to_markdown};
use notecraft_model::text::Dir;
use notecraft_model::{NodeKind, PageFormat};
use notecraft_store::assets::{MAX_ASSET_BYTES, MediaKind};
use notecraft_store::{Settings, assets, ops, page};
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// A note larger than this is not read: it is not a note a person wrote.
const MAX_NOTE_BYTES: u64 = 64 * 1024 * 1024;
/// How deep the walk goes. A vault deeper than this is not one a person made.
/// Folders past the cap are named in the report's skipped list, not dropped silently.
const MAX_DEPTH: usize = 64;
/// The colour an Obsidian `==highlight==` gets: the yellow of the Highlight tool.
const HIGHLIGHT: &str = "#ffff00";
const NOTE_SCHEME: &str = "obsidian-note:";
const FILE_SCHEME: &str = "obsidian-file:";

#[derive(Clone, Debug)]
pub struct ObsidianOptions {
    /// The vault folder.
    pub source: PathBuf,
    /// The notebooks folder to write into.
    pub dest: PathBuf,
    /// The format of every page written.
    pub format: PageFormat,
    /// Plan and report, write nothing.
    pub dry_run: bool,
    /// What to do when the notebooks folder already holds a notebook of the same name.
    pub existing: Existing,
    /// Only notes whose name, or the name of a folder above them, contains one of these words
    /// (ignoring case). Empty means all.
    pub only: Vec<String>,
    /// The notebook's name. `None` is the vault folder's name.
    pub notebook: Option<String>,
    /// Set from another thread to stop before the next note.
    pub cancelled: Option<Arc<AtomicBool>>,
}

impl ObsidianOptions {
    pub fn new(source: impl Into<PathBuf>, dest: impl Into<PathBuf>) -> Self {
        Self {
            source: source.into(),
            dest: dest.into(),
            format: PageFormat::Html,
            dry_run: false,
            existing: Existing::default(),
            only: Vec::new(),
            notebook: None,
            cancelled: None,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ObsidianReport {
    pub dry_run: bool,
    pub notebooks_made: usize,
    /// The notebook folder that was written. `None` for a dry run, a skip or a cancel.
    pub notebook: Option<PathBuf>,
    /// Previous notebook data still present after a replacement could not finish cleanup.
    pub replacement_backup: Option<PathBuf>,
    pub sections_imported: usize,
    pub pages: usize,
    /// Pictures copied into pages.
    pub images: usize,
    /// Other files copied into pages.
    pub files: usize,
    /// Links from one page to another.
    pub links: usize,
    /// `[[wikilinks]]` to a note that is not in the vault, or not imported; written as text.
    pub unresolved_links: usize,
    /// Embedded or linked files that were not found or could not be copied.
    pub missing_files: usize,
    /// Each of those: the note (vault-relative) and the file it names, with why it is missing.
    /// Written to `missing-files.txt` in the notebook.
    pub missing: Vec<MissingFile>,
    /// `.canvas` files, which have no page form yet.
    pub canvases_skipped: usize,
    pub rtl_pages: usize,
    pub skipped: Vec<Skipped>,
    pub cancelled: bool,
    pub elapsed: Duration,
}

impl fmt::Display for ObsidianReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mode = if self.dry_run { " (dry run, nothing written)" } else { "" };
        writeln!(f, "Obsidian import{mode}")?;
        writeln!(f, "  notebooks made: {}  sections: {}  pages: {}", self.notebooks_made, self.sections_imported, self.pages)?;
        if !self.dry_run {
            writeln!(f, "  pictures: {}  attached files: {}  links between pages: {}", self.images, self.files, self.links)?;
            writeln!(f, "  right-to-left pages: {}", self.rtl_pages)?;
        }
        if self.unresolved_links > 0 {
            writeln!(f, "  links to notes not imported, kept as text: {}", self.unresolved_links)?;
        }
        if self.missing_files > 0 {
            let listed = if self.dry_run { String::new() } else { format!(" (listed in {MISSING_LIST} in the notebook)") };
            writeln!(f, "  files not found or not copied: {}{listed}", self.missing_files)?;
        }
        if self.canvases_skipped > 0 {
            writeln!(f, "  canvases left out: {}", self.canvases_skipped)?;
        }
        if let Some(backup) = &self.replacement_backup {
            writeln!(f, "  some previous notebook data remains at {}", backup.display())?;
        }
        if self.cancelled {
            writeln!(f, "  cancelled: nothing of the unfinished notebook was kept")?;
        }
        if !self.skipped.is_empty() {
            writeln!(f, "  skipped: {}", self.skipped.len())?;
            let mut reasons: BTreeMap<&str, usize> = BTreeMap::new();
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

/// A file a note embeds or links to that did not reach the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingFile {
    /// The note, vault-relative: `Work/Kickoff.md`.
    pub note: String,
    /// The file as the note names it.
    pub target: String,
    /// Found in the vault but could not be copied (too large, or unreadable). `false`: not in the vault.
    pub found: bool,
}

/// The name of the list of missing files written into the notebook.
pub const MISSING_LIST: &str = "missing-files.txt";

/// Something that happened, for a progress display.
#[derive(Clone, Debug)]
pub enum ObsidianEvent<'a> {
    Found { notes: usize, files: usize },
    Note { index: usize, total: usize, title: &'a str },
    Done,
}

/// A note in the vault. Paths are vault-relative, with `/` between folders.
#[derive(Clone, Debug)]
struct Note {
    /// `Work/Kickoff.md`
    rel: String,
    /// `Work`, or empty at the vault root.
    dir: String,
    /// `Kickoff`
    stem: String,
}

/// Any other file in the vault: something a note can embed or link to.
#[derive(Clone, Debug)]
struct VaultFile {
    rel: String,
    name: String,
}

/// What the walk found, and the indexes a link is looked up in. Keys are lower case.
#[derive(Default)]
struct Vault {
    notes: Vec<Note>,
    files: Vec<VaultFile>,
    /// Folder (vault-relative) to its subfolders and notes, in name order.
    folders: BTreeMap<String, Folder>,
    note_by_path: HashMap<String, usize>,
    notes_by_name: HashMap<String, Vec<usize>>,
    file_by_path: HashMap<String, usize>,
    files_by_name: HashMap<String, Vec<usize>>,
    canvases: usize,
    /// Folders the walk left out, for example ones nested too deeply.
    skipped: Vec<Skipped>,
}

#[derive(Default, Clone)]
struct Folder {
    subfolders: Vec<String>,
    notes: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Note(usize),
    File(usize),
}

enum PlannedNode {
    Section { title: String, notes: Vec<usize> },
    Group { title: String, children: Vec<PlannedNode> },
}

/// Imports the Obsidian vault at `options.source` into `options.dest`.
pub fn import_vault(options: &ObsidianOptions, progress: &mut dyn FnMut(&ObsidianEvent)) -> Result<ObsidianReport, String> {
    let started = Instant::now();
    if !options.source.is_dir() {
        return Err(format!("the Obsidian vault {} is not a folder", options.source.display()));
    }
    let vault = walk(&options.source)?;
    if vault.notes.is_empty() {
        return Err(format!("no notes (.md files) were found in {}", options.source.display()));
    }
    let mut report =
        ObsidianReport { dry_run: options.dry_run, canvases_skipped: vault.canvases, skipped: vault.skipped.clone(), ..ObsidianReport::default() };

    let fallback = options.source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let title = clean_title(options.notebook.as_deref().unwrap_or(&fallback), "Obsidian vault");
    let (nodes, _) = plan_children(&vault, "", &options.only);
    let total = count_notes(&nodes);
    progress(&ObsidianEvent::Found { notes: total, files: vault.files.len() });
    if total == 0 {
        return Err(format!("no matching notes were found in {}", options.source.display()));
    }

    let resolved = resolved_destination(&options.dest).map_err(|e| format!("cannot resolve the notebook destination: {e}"))?;
    // Use the same parent traversal for preview and import. Preserve the caller's spelling
    // for ordinary paths.
    let dest = if options.dest.components().any(|part| part == Component::ParentDir) { &resolved } else { &options.dest };
    let existing = child_by_title(dest, &title, NodeKind::Notebook);
    if existing.is_some() && options.existing == Existing::Skip {
        report.skipped.push(Skipped { label: title, reason: "already in the destination".to_string(), file: None });
        report.elapsed = started.elapsed();
        progress(&ObsidianEvent::Done);
        return Ok(report);
    }

    if options.dry_run {
        report.notebooks_made = 1;
        let mut index = 0;
        dry_run_nodes(&vault, &nodes, &mut index, total, &mut report, progress);
        report.elapsed = started.elapsed();
        progress(&ObsidianEvent::Done);
        return Ok(report);
    }

    let source = options.source.canonicalize().map_err(|e| format!("cannot resolve the source vault: {e}"))?;
    if resolved.starts_with(&source) {
        return Err("the notebook destination must be outside the source vault".to_string());
    }
    if let Some(orig) = existing.as_deref()
        && options.existing == Existing::Replace
    {
        let original = orig.canonicalize().map_err(|e| format!("cannot resolve the replacement target: {e}"))?;
        if source.starts_with(&original) || original.starts_with(&source) {
            return Err("the replacement target overlaps the source vault".to_string());
        }
    }

    let settings = Settings::default_location();
    // The new notebook is written first; create_notebook picks a unique folder while an older
    // one is still there. For Replace, the older one is removed only once every write worked.
    // Keep imports beside a notebook of the same name as `Name (2)`, so the two can be told apart.
    let title = if existing.is_some() && options.existing == Existing::Keep { free_title(dest, &title) } else { title };
    let nb_dir = ops::create_notebook(dest, &title, Some(options.format), &settings).map_err(|e| e.to_string())?;
    let mut nb_report = ObsidianReport::default();
    let written = write_notebook(options, &settings, &vault, &nb_dir, &nodes, total, &mut nb_report, progress);
    if let Err(err) = written {
        let _ = ops::delete_node(dest, &nb_dir);
        return Err(err);
    }
    if !nb_report.cancelled && !cancelled(options) && !nb_report.missing.is_empty() {
        let list = missing_list(&nb_report.missing);
        if let Err(e) = fs::write(nb_dir.join(MISSING_LIST), list) {
            let _ = ops::delete_node(dest, &nb_dir);
            return Err(format!("cannot write {MISSING_LIST}: {e}"));
        }
    }
    if nb_report.cancelled || cancelled(options) {
        ops::delete_node(dest, &nb_dir).map_err(|e| format!("could not remove the cancelled import at {}: {e}", nb_dir.display()))?;
        report.cancelled = true;
        report.elapsed = started.elapsed();
        progress(&ObsidianEvent::Done);
        return Ok(report);
    }
    let mut written_to = nb_dir.clone();
    if let Some(orig) = existing.as_deref()
        && options.existing == Existing::Replace
    {
        if !report.skipped.is_empty() || !nb_report.skipped.is_empty() {
            let skipped = report.skipped.iter().chain(&nb_report.skipped);
            let reasons = skipped.clone().take(5).map(|note| format!("{:?}: {}", note.label, note.reason)).collect::<Vec<_>>().join("; ");
            let more = skipped.count().saturating_sub(5);
            let extra = if more > 0 { format!(" (and {more} more)") } else { String::new() };
            let mut error = format!("the existing notebook was kept because the source could not be imported completely: {reasons}{extra}");
            if let Err(e) = ops::delete_node(dest, &nb_dir) {
                error.push_str(&format!("; could not remove the incomplete replacement at {}: {e}", nb_dir.display()));
            }
            return Err(error);
        }
        report.replacement_backup = publish_replacement(dest, orig, &nb_dir)?;
        written_to = orig.to_path_buf();
    }
    report.notebook = Some(written_to);

    report.notebooks_made = 1;
    report.sections_imported = nb_report.sections_imported;
    report.pages = nb_report.pages;
    report.images = nb_report.images;
    report.files = nb_report.files;
    report.links = nb_report.links;
    report.unresolved_links = nb_report.unresolved_links;
    report.missing_files = nb_report.missing_files;
    report.missing = nb_report.missing;
    report.rtl_pages = nb_report.rtl_pages;
    report.skipped.extend(nb_report.skipped);
    report.elapsed = started.elapsed();
    progress(&ObsidianEvent::Done);
    Ok(report)
}

/// Move the previous notebook aside before publishing; do not delete it until the new
/// notebook is in place. A failed publish restores the original name when possible.
fn publish_replacement(root: &Path, original: &Path, staged: &Path) -> Result<Option<PathBuf>, String> {
    let fail = |reason: String| match ops::delete_node(root, staged) {
        Ok(_) => reason,
        Err(e) => format!("{reason}; unfinished replacement remains at {}: {e}", staged.display()),
    };
    if !fs::symlink_metadata(original).is_ok_and(|m| m.is_dir()) {
        return Err(fail("the notebook to replace is not a regular directory".to_string()));
    }
    let mut backup_dir = None;
    for index in 1..=1000 {
        let path = root.join(format!(".obsidian-replace-{index}"));
        match fs::create_dir(&path) {
            Ok(()) => {
                backup_dir = Some(path);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(fail(format!("could not create a replacement recovery folder: {e}"))),
        }
    }
    let backup_dir = backup_dir.ok_or_else(|| fail("could not allocate a replacement recovery folder".to_string()))?;
    let original_copy = backup_dir.join("previous");
    if let Err(e) = fs::rename(original, &original_copy) {
        let _ = fs::remove_dir(&backup_dir);
        return Err(fail(format!("could not set aside the previous notebook: {e}")));
    }
    if let Err(publish_err) = fs::rename(staged, original) {
        if let Err(restore_err) = fs::rename(&original_copy, original) {
            return Err(format!(
                "could not publish the replacement: {publish_err}; could not restore the original: {restore_err}; previous notebook is at {}; replacement is at {}",
                original_copy.display(),
                staged.display(),
            ));
        }
        let _ = fs::remove_dir(&backup_dir);
        return Err(fail(format!("could not publish the replacement; the previous notebook was restored: {publish_err}")));
    }
    if ops::delete_node(root, &original_copy).is_err() {
        return Ok(Some(original_copy));
    }
    let _ = fs::remove_dir(&backup_dir);
    Ok(None)
}

// Follow existing directory links before interpreting ".."; lexical normalization alone
// would give the wrong destination when a link points into another directory tree.
fn resolved_destination(path: &Path) -> std::io::Result<PathBuf> {
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else if path.has_root() || matches!(path.components().next(), Some(Component::Prefix(_))) {
        std::path::absolute(path)?
    } else {
        std::env::current_dir()?.join(path)
    };
    let mut resolved = PathBuf::new();
    for part in path.components() {
        match part {
            Component::Prefix(_) => resolved.push(part.as_os_str()),
            Component::RootDir => {
                resolved.push(part.as_os_str());
                resolved = resolved.canonicalize()?;
            }
            Component::CurDir => {}
            Component::ParentDir => {
                resolved.pop();
            }
            Component::Normal(name) => {
                resolved.push(name);
                match fs::symlink_metadata(&resolved) {
                    Ok(_) => {
                        resolved = resolved.canonicalize()?;
                        if !fs::metadata(&resolved)?.is_dir() {
                            return Err(std::io::Error::new(std::io::ErrorKind::NotADirectory, "not a notebook directory"));
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e),
                }
            }
        }
    }
    Ok(resolved)
}

/// `title`, or `title (2)`, `title (3)` and so on: the first no notebook in `dest` has.
fn free_title(dest: &Path, title: &str) -> String {
    (2..10_000)
        .map(|n| {
            let suffix = format!(" ({n})");
            let base: String = title.chars().take(ops::MAX_TITLE.saturating_sub(suffix.chars().count())).collect();
            format!("{}{suffix}", base.trim_end())
        })
        .find(|candidate| child_by_title(dest, candidate, NodeKind::Notebook).is_none())
        .unwrap_or_else(|| title.to_string())
}

fn note_missing(report: &mut ObsidianReport, note: &str, target: &str, found: bool) {
    report.missing_files += 1;
    report.missing.push(MissingFile { note: note.to_string(), target: target.to_string(), found });
}

/// The text of `missing-files.txt`: each note in path order, with the files it names that did
/// not reach its page.
fn missing_list(missing: &[MissingFile]) -> String {
    let mut by_note: BTreeMap<&str, Vec<&MissingFile>> = BTreeMap::new();
    for m in missing {
        by_note.entry(m.note.as_str()).or_default().push(m);
    }
    let mut out = String::from(
        "Files that notes in the Obsidian vault embed or link to, which did not reach their page.\n\
         A file not in the vault is shown as Obsidian showed it: as a broken embed or link.\n",
    );
    for (note, files) in by_note {
        out.push('\n');
        out.push_str(note);
        out.push('\n');
        for m in files {
            let why = if m.found { "found, but could not be copied" } else { "not in the vault" };
            out.push_str(&format!("  {} ({why})\n", m.target));
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Walk and plan

fn walk(root: &Path) -> Result<Vault, String> {
    let mut vault = Vault::default();
    let mut stack: Vec<(PathBuf, String, usize)> = vec![(root.to_path_buf(), String::new(), 0)];
    while let Some((dir, rel, depth)) = stack.pop() {
        let entries = fs::read_dir(&dir).map_err(|e| format!("cannot read the folder {}: {e}", dir.display()))?;
        let mut names: Vec<(String, PathBuf, bool)> = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            // Obsidian's settings, its trash and every other hidden folder or file.
            if name.starts_with('.') {
                continue;
            }
            // A link is not followed: it could lead out of the vault, or round in a circle.
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_symlink() {
                continue;
            }
            names.push((name, entry.path(), kind.is_dir()));
        }
        names.sort_by(|a, b| natural_key(&a.0).cmp(&natural_key(&b.0)).then_with(|| a.0.cmp(&b.0)));
        let mut folder = Folder::default();
        for (name, path, is_dir) in names {
            let child_rel = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            if is_dir {
                if depth < MAX_DEPTH {
                    folder.subfolders.push(child_rel.clone());
                    stack.push((path, child_rel, depth + 1));
                } else {
                    // Past the depth cap: name the folder in the report instead
                    // of letting its notes vanish without a word.
                    vault.skipped.push(Skipped { label: child_rel, reason: "nested too deeply".to_string(), file: None });
                }
                continue;
            }
            let lower = name.to_lowercase();
            let stem = if lower.ends_with(".md") { name.get(..name.len() - 3).map(str::to_string) } else { None };
            if let Some(stem) = stem {
                let idx = vault.notes.len();
                vault.note_by_path.insert(child_rel.to_lowercase(), idx);
                vault.notes_by_name.entry(stem.to_lowercase()).or_default().push(idx);
                vault.notes.push(Note { rel: child_rel, dir: rel.clone(), stem });
                folder.notes.push(idx);
            } else {
                if lower.ends_with(".canvas") {
                    vault.canvases += 1;
                }
                let idx = vault.files.len();
                vault.file_by_path.insert(child_rel.to_lowercase(), idx);
                vault.files_by_name.entry(lower).or_default().push(idx);
                vault.files.push(VaultFile { rel: child_rel, name });
            }
        }
        vault.folders.insert(rel, folder);
    }
    // Two notes or files of one name: the nearest the vault root wins, then the first by path.
    let depth = |rel: &str| rel.matches('/').count();
    for ids in vault.notes_by_name.values_mut() {
        ids.sort_by(|&a, &b| {
            let (ra, rb) = (&vault.notes[a].rel, &vault.notes[b].rel);
            depth(ra).cmp(&depth(rb)).then_with(|| ra.cmp(rb))
        });
    }
    for ids in vault.files_by_name.values_mut() {
        ids.sort_by(|&a, &b| {
            let (ra, rb) = (&vault.files[a].rel, &vault.files[b].rel);
            depth(ra).cmp(&depth(rb)).then_with(|| ra.cmp(rb))
        });
    }
    Ok(vault)
}

/// Sorts names the way a person reads them: `Note 2` before `Note 10`, case ignored.
fn natural_key(name: &str) -> Vec<(u8, String)> {
    let mut out = Vec::new();
    let mut digits = String::new();
    let mut text = String::new();
    let push_digits = |digits: &mut String, out: &mut Vec<(u8, String)>| {
        if !digits.is_empty() {
            out.push((0, format!("{:0>20}", digits.trim_start_matches('0'))));
            digits.clear();
        }
    };
    for c in name.to_lowercase().chars() {
        if c.is_ascii_digit() {
            if !text.is_empty() {
                out.push((1, std::mem::take(&mut text)));
            }
            digits.push(c);
        } else {
            push_digits(&mut digits, &mut out);
            text.push(c);
        }
    }
    push_digits(&mut digits, &mut out);
    if !text.is_empty() {
        out.push((1, text));
    }
    out
}

fn last_segment(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}

fn matches_only(only: &[String], text: &str) -> bool {
    if only.is_empty() {
        return true;
    }
    let lower = text.to_lowercase();
    only.iter().any(|w| lower.contains(&w.to_lowercase()))
}

/// The sections and groups for the folders under `rel`, then a "Notes" section for the notes
/// directly in it, and how many of the nodes came from subfolders. A folder with no notes
/// anywhere under it makes nothing.
fn plan_children(vault: &Vault, rel: &str, only: &[String]) -> (Vec<PlannedNode>, usize) {
    let Some(folder) = vault.folders.get(rel) else { return (Vec::new(), 0) };
    let mut nodes = Vec::new();
    for sub in &folder.subfolders {
        if let Some(node) = plan_folder(vault, sub, only) {
            nodes.push(node);
        }
    }
    let subfolder_nodes = nodes.len();
    let direct: Vec<usize> = folder.notes.iter().copied().filter(|&i| matches_only(only, &vault.notes[i].rel)).collect();
    if !direct.is_empty() {
        nodes.push(PlannedNode::Section { title: "Notes".to_string(), notes: direct });
    }
    (nodes, subfolder_nodes)
}

/// A folder of notes only is a section; a folder with folders of notes under it is a group.
fn plan_folder(vault: &Vault, rel: &str, only: &[String]) -> Option<PlannedNode> {
    let title = clean_title(last_segment(rel), "Section");
    let (mut children, subfolder_nodes) = plan_children(vault, rel, only);
    // Only its own notes means no subfolder made a node and the direct notes did.
    // Decide it from the plan just made: asking each subfolder again would re-plan
    // the whole subtree, doubling the work at every level of a single-child chain.
    // A single child section is not enough on its own, because one subfolder can
    // plan as a section, and that folder is a group holding it.
    let only_own_notes = subfolder_nodes == 0 && !children.is_empty();
    if only_own_notes && let Some(PlannedNode::Section { notes, .. }) = children.pop() {
        return Some(PlannedNode::Section { title, notes });
    }
    if children.is_empty() { None } else { Some(PlannedNode::Group { title, children }) }
}

fn count_notes(nodes: &[PlannedNode]) -> usize {
    nodes
        .iter()
        .map(|n| match n {
            PlannedNode::Section { notes, .. } => notes.len(),
            PlannedNode::Group { children, .. } => count_notes(children),
        })
        .sum()
}

fn dry_run_nodes(
    vault: &Vault,
    nodes: &[PlannedNode],
    index: &mut usize,
    total: usize,
    report: &mut ObsidianReport,
    progress: &mut dyn FnMut(&ObsidianEvent),
) {
    for node in nodes {
        match node {
            PlannedNode::Section { notes, .. } => {
                report.sections_imported += 1;
                for &i in notes {
                    *index += 1;
                    report.pages += 1;
                    progress(&ObsidianEvent::Note { index: *index, total, title: &vault.notes[i].stem });
                }
            }
            PlannedNode::Group { children, .. } => dry_run_nodes(vault, children, index, total, report, progress),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Write

fn cancelled(options: &ObsidianOptions) -> bool {
    options.cancelled.as_ref().is_some_and(|c| c.load(Ordering::Relaxed))
}

#[allow(clippy::too_many_arguments)]
fn write_notebook(
    options: &ObsidianOptions,
    settings: &Settings,
    vault: &Vault,
    nb_dir: &Path,
    nodes: &[PlannedNode],
    total: usize,
    report: &mut ObsidianReport,
    progress: &mut dyn FnMut(&ObsidianEvent),
) -> Result<(), String> {
    // Pass one: every folder, so each page's place is known before any link is written.
    let mut pages: Vec<(usize, PathBuf)> = Vec::new();
    make_folders(options, settings, vault, nb_dir, nodes, &mut pages, report)?;
    if report.cancelled {
        return Ok(());
    }
    let page_dirs: HashMap<usize, PathBuf> = pages.iter().cloned().collect();

    // Pass two: the pages.
    for (n, (note, dir)) in pages.iter().enumerate() {
        if cancelled(options) {
            report.cancelled = true;
            return Ok(());
        }
        progress(&ObsidianEvent::Note { index: n + 1, total, title: &vault.notes[*note].stem });
        write_page(options, vault, *note, dir, &page_dirs, report)?;
    }
    Ok(())
}

fn make_folders(
    options: &ObsidianOptions,
    settings: &Settings,
    vault: &Vault,
    parent: &Path,
    nodes: &[PlannedNode],
    pages: &mut Vec<(usize, PathBuf)>,
    report: &mut ObsidianReport,
) -> Result<(), String> {
    for node in nodes {
        if cancelled(options) {
            report.cancelled = true;
            return Ok(());
        }
        match node {
            PlannedNode::Section { title, notes } => {
                let section = ops::create_node(parent, title, NodeKind::Section, Some(options.format), settings).map_err(|e| e.to_string())?;
                report.sections_imported += 1;
                for &i in notes {
                    let title = clean_title(&vault.notes[i].stem, "Untitled page");
                    let dir = ops::create_node(&section, &title, NodeKind::Page, Some(options.format), settings).map_err(|e| e.to_string())?;
                    report.pages += 1;
                    pages.push((i, dir));
                }
            }
            PlannedNode::Group { title, children } => {
                let group = ops::create_node(parent, title, NodeKind::SectionGroup, Some(options.format), settings).map_err(|e| e.to_string())?;
                make_folders(options, settings, vault, &group, children, pages, report)?;
                if report.cancelled {
                    return Ok(());
                }
            }
        }
    }
    Ok(())
}

/// What a page needs while its links and pictures are being rewritten.
struct PageCtx<'a> {
    source: &'a Path,
    vault: &'a Vault,
    note: &'a Note,
    page_dir: &'a Path,
    page_dirs: &'a HashMap<usize, PathBuf>,
    /// Files already copied into this page, so one embedded twice is copied once.
    attached: HashMap<usize, String>,
}

fn write_page(
    options: &ObsidianOptions,
    vault: &Vault,
    note_idx: usize,
    page_dir: &Path,
    page_dirs: &HashMap<usize, PathBuf>,
    report: &mut ObsidianReport,
) -> Result<(), String> {
    let note = &vault.notes[note_idx];
    let path = options.source.join(&note.rel);
    let raw = match fs::metadata(&path) {
        Ok(m) if m.len() > MAX_NOTE_BYTES => {
            report.skipped.push(Skipped { label: note.rel.clone(), reason: "too large to read".to_string(), file: Some(path) });
            String::new()
        }
        _ => match fs::read(&path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(e) => {
                report.skipped.push(Skipped { label: note.rel.clone(), reason: format!("cannot be read: {e}"), file: Some(path) });
                String::new()
            }
        },
    };

    let mut ctx = PageCtx { source: &options.source, vault, note, page_dir, page_dirs, attached: HashMap::new() };
    let text = to_markdown(&raw, &ctx, report);
    let mut blocks = markdown::parse(&text);
    rewrite_blocks(&mut blocks, &mut ctx, report);

    let title = clean_title(&note.stem, "Untitled page");
    let rendered = match options.format {
        PageFormat::Html => blocks_to_html(&blocks),
        PageFormat::Cmgfm => blocks_to_markdown(&blocks),
    };
    page::save_body(page_dir, &rendered).map_err(|e| e.to_string())?;
    if reads_right_to_left(&title, &blocks) {
        page::set_direction(page_dir, Some(Dir::Rtl)).map_err(|e| e.to_string())?;
        report.rtl_pages += 1;
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Obsidian syntax to standard Markdown

/// Takes off the front matter and comments, and turns embeds, wikilinks, highlights and block
/// ids into standard Markdown. Code, fenced or inline, is left exactly as it is.
fn to_markdown(raw: &str, ctx: &PageCtx, report: &mut ObsidianReport) -> String {
    let text = raw.strip_prefix('\u{feff}').unwrap_or(raw).replace("\r\n", "\n");
    let body = strip_front_matter(&text);
    let mut out = String::with_capacity(body.len());
    let mut fence: Option<(char, usize)> = None;
    let mut in_comment = false;
    for line in body.split('\n') {
        if !in_comment {
            if let Some((ch, len)) = fence {
                out.push_str(line);
                out.push('\n');
                if fence_marker(line).is_some_and(|(c, l)| c == ch && l >= len) {
                    fence = None;
                }
                continue;
            }
            if let Some(marker) = fence_marker(line) {
                fence = Some(marker);
                out.push_str(line);
                out.push('\n');
                continue;
            }
        }
        if !in_comment && let Some(title) = callout_title(line) {
            // The title is a quote of its own, so the body that follows does not run into it.
            out.push_str(&format!("> {title}\n\n"));
            continue;
        }
        let converted = convert_line(line, &mut in_comment, ctx, report);
        out.push_str(&strip_block_id(&converted));
        out.push('\n');
    }
    out
}

/// The title of a callout's first line, `> [!warning] Careful` or `> [!tip]-`: its own words, or
/// else its kind with a capital letter. The kind and the fold mark are Obsidian's alone.
fn callout_title(line: &str) -> Option<String> {
    let rest = line.trim_start().strip_prefix('>')?.trim_start().strip_prefix("[!")?;
    let (kind, title) = rest.split_once(']')?;
    if kind.is_empty() || !kind.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') {
        return None;
    }
    let title = title.trim_start_matches(['+', '-']).trim();
    if !title.is_empty() {
        return Some(title.to_string());
    }
    let mut chars = kind.chars();
    let first = chars.next()?;
    Some(first.to_uppercase().chain(chars).collect())
}

/// The body after a leading `---` ... `---` (or `...`) block. Text without one is kept whole.
fn strip_front_matter(text: &str) -> &str {
    let Some(rest) = text.strip_prefix("---\n") else { return text };
    let mut at = 0;
    for line in rest.split_inclusive('\n') {
        let bare = line.trim_end();
        at += line.len();
        if bare == "---" || bare == "..." {
            return rest.get(at..).unwrap_or("");
        }
    }
    text
}

/// A fence line (three or more backticks or tildes, indented up to three spaces): its character
/// and length.
fn fence_marker(line: &str) -> Option<(char, usize)> {
    let t = line.trim_start_matches(' ');
    if line.len() - t.len() > 3 {
        return None;
    }
    let ch = t.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let len = t.chars().take_while(|c| *c == ch).count();
    // Backticks with another one after them are inline code, not a fence.
    (len >= 3 && (ch == '~' || !t[len..].contains(ch))).then_some((ch, len))
}

/// A block id at the end of a line (` ^abc-1`), which only Obsidian reads.
fn strip_block_id(line: &str) -> String {
    let trimmed = line.trim_end();
    if let Some((before, id)) = trimmed.rsplit_once(" ^")
        && !id.is_empty()
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return before.to_string();
    }
    line.to_string()
}

fn convert_line(line: &str, in_comment: &mut bool, ctx: &PageCtx, report: &mut ObsidianReport) -> String {
    // A line that is nothing but one picture embed becomes a picture block, which keeps a width.
    if !*in_comment && let Some(block) = lone_embed(line.trim(), ctx) {
        return block;
    }
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' && chars.get(i + 1) == Some(&'%') {
            *in_comment = !*in_comment;
            i += 2;
            continue;
        }
        if *in_comment {
            i += 1;
            continue;
        }
        // Inline code: copied as it is, up to the run of backticks that closes it.
        if chars[i] == '`' {
            let run = chars[i..].iter().take_while(|c| **c == '`').count();
            let end = closing_backticks(&chars, i + run, run).map_or(i + run, |close| close + run);
            out.extend(&chars[i..end]);
            i = end;
            continue;
        }
        if chars[i] == '\\' && i + 1 < chars.len() {
            out.extend(&chars[i..i + 2]);
            i += 2;
            continue;
        }
        let embed = chars[i] == '!' && chars.get(i + 1) == Some(&'[') && chars.get(i + 2) == Some(&'[');
        let open = if embed { 3 } else { 2 };
        if (embed || (chars[i] == '[' && chars.get(i + 1) == Some(&'[')))
            && let Some(end) = find_seq(&chars, i + open, &[']', ']'])
        {
            let inner: String = chars[i + open..end].iter().collect();
            if !inner.trim().is_empty() {
                out.push_str(&wikilink(&inner, embed, ctx, report));
                i = end + 2;
                continue;
            }
        }
        if chars[i] == '='
            && chars.get(i + 1) == Some(&'=')
            && let Some(end) = find_seq(&chars, i + 2, &['=', '='])
        {
            let inner: String = chars[i + 2..end].iter().collect();
            if !inner.is_empty() && !inner.starts_with(' ') && !inner.ends_with(' ') && !inner.contains('`') {
                out.push_str(&format!("<span style=\"background-color: {HIGHLIGHT}\">{inner}</span>"));
                i = end + 2;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn closing_backticks(chars: &[char], from: usize, run: usize) -> Option<usize> {
    let mut j = from;
    while j < chars.len() {
        if chars[j] == '`' {
            let n = chars[j..].iter().take_while(|c| **c == '`').count();
            if n == run {
                return Some(j);
            }
            j += n;
        } else {
            j += 1;
        }
    }
    None
}

fn find_seq(chars: &[char], from: usize, seq: &[char]) -> Option<usize> {
    (from..chars.len()).find(|&j| chars.get(j..j + seq.len()) == Some(seq))
}

/// `![[pic.png|300]]` alone on its line, as an `<img>` line with its width.
fn lone_embed(line: &str, ctx: &PageCtx) -> Option<String> {
    let inner = line.strip_prefix("![[")?.strip_suffix("]]")?;
    if inner.contains("]]") || inner.contains("[[") {
        return None;
    }
    let (target, extra) = split_alias(inner);
    let Some(Target::File(f)) = resolve(ctx.vault, &ctx.note.dir, strip_heading(target)) else { return None };
    let name = &ctx.vault.files[f].name;
    if assets::media_kind(name) != MediaKind::Image {
        return None;
    }
    let mut tag = format!("<img src=\"{FILE_SCHEME}{f}\" alt=\"{}\"", attr_escape(name));
    if let Some((w, h)) = extra.and_then(parse_size) {
        tag.push_str(&format!(" width=\"{w}\""));
        if let Some(h) = h {
            tag.push_str(&format!(" height=\"{h}\""));
        }
    }
    tag.push('>');
    Some(tag)
}

/// `300` or `300x200`, the size an embed may give after its `|`.
fn parse_size(text: &str) -> Option<(u32, Option<u32>)> {
    let text = text.trim();
    match text.split_once('x') {
        Some((w, h)) => Some((w.trim().parse().ok()?, Some(h.trim().parse().ok()?))),
        None => Some((text.parse().ok()?, None)),
    }
}

fn attr_escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}

/// `target|alias` (a table cell writes `target\|alias`).
fn split_alias(inner: &str) -> (&str, Option<&str>) {
    match inner.split_once('|') {
        Some((t, a)) => (t.strip_suffix('\\').unwrap_or(t), Some(a)),
        None => (inner, None),
    }
}

/// The note part of `Note#Heading` or `Note#^block`.
fn strip_heading(target: &str) -> &str {
    target.split('#').next().unwrap_or(target)
}

/// Link text, with the characters Markdown would read as syntax escaped.
fn md_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '\\' | '[' | ']' | '*' | '_' | '`' | '<' | '>' | '!' | '#' | '|' | '$' | '~') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// One `[[...]]` or `![[...]]`, as standard Markdown with a placeholder target.
fn wikilink(inner: &str, embed: bool, ctx: &PageCtx, report: &mut ObsidianReport) -> String {
    let (target, alias) = split_alias(inner);
    let path = strip_heading(target).trim();
    let heading = target.split_once('#').map(|(_, h)| h.trim_start_matches('^').trim()).filter(|h| !h.is_empty());
    let resolved = if path.is_empty() { None } else { resolve(ctx.vault, &ctx.note.dir, path) };
    match resolved {
        Some(Target::File(f)) => {
            let name = &ctx.vault.files[f].name;
            if embed && assets::media_kind(name) == MediaKind::Image {
                format!("![{}]({FILE_SCHEME}{f})", md_text(name))
            } else {
                let label = alias.filter(|a| !a.trim().is_empty() && parse_size(a).is_none()).unwrap_or(name);
                format!("[{}]({FILE_SCHEME}{f})", md_text(label))
            }
        }
        Some(Target::Note(n)) if ctx.page_dirs.contains_key(&n) => {
            let label = note_label(&ctx.vault.notes[n].stem, alias, heading);
            format!("[{}]({NOTE_SCHEME}{n})", md_text(&label))
        }
        _ => {
            if path.is_empty() {
                // `[[#Heading]]`: a place in this page, which has no anchor to link to yet.
                return md_text(heading.unwrap_or(inner));
            }
            if embed && looks_like_file(path) {
                note_missing(report, &ctx.note.rel, path, false);
                return md_text(&format!("![[{inner}]]"));
            }
            report.unresolved_links += 1;
            let stem = last_segment(path);
            let stem = stem.strip_suffix(".md").unwrap_or(stem);
            md_text(&note_label(stem, alias, heading))
        }
    }
}

fn note_label(stem: &str, alias: Option<&str>, heading: Option<&str>) -> String {
    match (alias.map(str::trim).filter(|a| !a.is_empty()), heading) {
        (Some(a), _) => a.to_string(),
        (None, Some(h)) => format!("{stem} > {h}"),
        (None, None) => stem.to_string(),
    }
}

/// Whether a target names a file other than a note: it has an extension that is not `.md`.
fn looks_like_file(target: &str) -> bool {
    let name = last_segment(target);
    name.rsplit_once('.').is_some_and(|(stem, ext)| !stem.is_empty() && !ext.is_empty() && !ext.eq_ignore_ascii_case("md") && !ext.contains(' '))
}

/// Finds what a link names, the way Obsidian does: from the note's own folder, then from the
/// vault root, then by name anywhere in the vault.
fn resolve(vault: &Vault, from_dir: &str, target: &str) -> Option<Target> {
    let target = target.trim().replace('\\', "/");
    let target = target.trim_start_matches("./");
    if target.is_empty() {
        return None;
    }
    let note = || resolve_note(vault, from_dir, target);
    let file = || resolve_file(vault, from_dir, target);
    if looks_like_file(target) { file().or_else(note) } else { note().or_else(file) }
}

fn candidates(from_dir: &str, target: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(rel) = normalise(&format!("{from_dir}/{target}")) {
        out.push(rel.to_lowercase());
    }
    if let Some(abs) = normalise(target.trim_start_matches('/')) {
        let abs = abs.to_lowercase();
        if !out.contains(&abs) {
            out.push(abs);
        }
    }
    out
}

fn resolve_note(vault: &Vault, from_dir: &str, target: &str) -> Option<Target> {
    let lower = target.to_lowercase();
    let base = lower.strip_suffix(".md").unwrap_or(&lower);
    for c in candidates(from_dir, base) {
        if let Some(&i) = vault.note_by_path.get(&format!("{c}.md")) {
            return Some(Target::Note(i));
        }
    }
    if !base.contains('/') {
        return vault.notes_by_name.get(base).and_then(|v| v.first()).map(|&i| Target::Note(i));
    }
    // A path that is not in the vault as written: a partial path, or one whose folders were
    // moved or renamed since the link was made. The note of that name whose folders match the
    // most of the link's, from the end, wins; then the one nearest the vault root.
    let wanted: Vec<&str> = base.split('/').filter(|s| !s.is_empty()).collect();
    let name = wanted.last()?;
    let shared = |rel: &str| {
        let lower = rel.to_lowercase();
        let have: Vec<&str> = lower.strip_suffix(".md").unwrap_or(&lower).split('/').collect();
        have.iter().rev().zip(wanted.iter().rev()).take_while(|(a, b)| a == b).count()
    };
    vault
        .notes_by_name
        .get(*name)?
        .iter()
        .max_by_key(|&&i| {
            let rel = &vault.notes[i].rel;
            (shared(rel), std::cmp::Reverse((rel.matches('/').count(), rel.clone())))
        })
        .map(|&i| Target::Note(i))
}

fn resolve_file(vault: &Vault, from_dir: &str, target: &str) -> Option<Target> {
    for c in candidates(from_dir, target) {
        if let Some(&i) = vault.file_by_path.get(&c) {
            return Some(Target::File(i));
        }
    }
    vault.files_by_name.get(&last_segment(target).to_lowercase()).and_then(|v| v.first()).map(|&i| Target::File(i))
}

/// A vault-relative path with `.` and `..` worked out. `None` when it would leave the vault.
fn normalise(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    Some(parts.join("/"))
}

// ---------------------------------------------------------------------------------------------
// Links and pictures in the parsed page

fn rewrite_blocks(blocks: &mut [Block], ctx: &mut PageCtx, report: &mut ObsidianReport) {
    for block in blocks {
        match block {
            Block::Heading { spans, .. } | Block::Paragraph(spans, _) | Block::Item { spans, .. } | Block::Quote(spans, _) => {
                rewrite_spans(spans, ctx, report);
            }
            Block::Table { head, rows, .. } => {
                for cell in head.iter_mut().chain(rows.iter_mut().flatten()) {
                    rewrite_spans(cell, ctx, report);
                }
            }
            Block::Image { src, .. } => {
                if let Some(new) = rewrite_target(src, ctx, report) {
                    *src = new;
                }
            }
            Block::Code { .. } | Block::MathBlock(..) | Block::Rule(_) | Block::Drawing { .. } => {}
        }
    }
}

fn rewrite_spans(spans: &mut [Span], ctx: &mut PageCtx, report: &mut ObsidianReport) {
    // A link over several spans (a bold word in it) is one link: it is counted once.
    let mut last_link: Option<String> = None;
    for span in spans {
        if let Some(target) = span.link.clone() {
            let before = report.links;
            if let Some(new) = rewrite_target(&target, ctx, report) {
                span.link = Some(new);
            }
            if last_link.as_deref() == Some(target.as_str()) {
                report.links = before;
            }
            last_link = Some(target);
        } else {
            last_link = None;
        }
        if let Some(src) = span.image.clone()
            && let Some(new) = rewrite_target(&src, ctx, report)
        {
            span.image = Some(new);
        }
    }
}

/// The link a target becomes in the page, or `None` to keep it as written.
fn rewrite_target(target: &str, ctx: &mut PageCtx, report: &mut ObsidianReport) -> Option<String> {
    let found = if let Some(n) = target.strip_prefix(NOTE_SCHEME) {
        n.parse().ok().map(Target::Note)
    } else if let Some(f) = target.strip_prefix(FILE_SCHEME) {
        f.parse().ok().map(Target::File)
    } else if is_external(target) {
        return None;
    } else {
        // A standard Markdown link or picture with a path in the vault.
        let path = percent_decode(target.split(['#', '?']).next().unwrap_or(target));
        let found = resolve(ctx.vault, &ctx.note.dir, &path);
        if found.is_none() && looks_like_file(&path) {
            note_missing(report, &ctx.note.rel, &path, false);
        }
        found
    }?;
    match found {
        Target::Note(n) => {
            let dir = ctx.page_dirs.get(&n)?;
            report.links += 1;
            Some(relative_link(ctx.page_dir, dir))
        }
        Target::File(f) => attach(f, ctx, report),
    }
}

fn is_external(target: &str) -> bool {
    if target.starts_with('#') || target.starts_with("//") {
        return true;
    }
    // A scheme: letters, digits, `+`, `-` or `.`, then `:`, before any `/`.
    target
        .split_once(':')
        .is_some_and(|(scheme, _)| !scheme.is_empty() && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')))
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(b) = text.get(i + 1..i + 3).and_then(|hex| u8::from_str_radix(hex, 16).ok())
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

/// Copies a vault file into the page's assets once, and returns its link.
fn attach(f: usize, ctx: &mut PageCtx, report: &mut ObsidianReport) -> Option<String> {
    if let Some(rel) = ctx.attached.get(&f) {
        return Some(rel.clone());
    }
    let file = &ctx.vault.files[f];
    let path = ctx.source.join(&file.rel);
    let readable = fs::metadata(&path).is_ok_and(|m| m.len() <= MAX_ASSET_BYTES);
    let copied = if readable { fs::read(&path).ok().and_then(|bytes| assets::attach_bytes(ctx.page_dir, &file.name, &bytes).ok()) } else { None };
    let Some(rel) = copied else {
        note_missing(report, &ctx.note.rel, &file.rel, true);
        return None;
    };
    if assets::media_kind(&file.name) == MediaKind::Image {
        report.images += 1;
    } else {
        report.files += 1;
    }
    ctx.attached.insert(f, rel.clone());
    Some(rel)
}

/// The relative link from one page folder to another: `../other-page/`.
fn relative_link(from: &Path, to: &Path) -> String {
    let from: Vec<Component> = from.components().collect();
    let to: Vec<Component> = to.components().collect();
    let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut out = String::new();
    for _ in common..from.len() {
        out.push_str("../");
    }
    for c in &to[common..] {
        out.push_str(&c.as_os_str().to_string_lossy());
        out.push('/');
    }
    if out.is_empty() { "./".to_string() } else { out }
}

#[cfg(test)]
mod replacement_tests {
    use super::*;
    use notecraft_store::testing::TempDir;

    #[test]
    fn imports_through_a_missing_parent_segment() {
        let root = TempDir::new("obsidian-destination-parent");
        let source = root.path().join("Vault");
        fs::create_dir(&source).expect("create vault");
        fs::write(source.join("Note.md"), "hello").expect("write note");
        let destination = root.path().join("missing/../notebooks");

        let report = import_vault(&ObsidianOptions::new(&source, &destination), &mut |_| {}).expect("import through parent");

        assert!(report.notebook.expect("imported notebook").starts_with(root.path().join("notebooks").canonicalize().expect("destination")));
        assert!(!root.path().join("missing").exists());

        let inside_source = source.join("missing/../notebooks");
        let error = import_vault(&ObsidianOptions::new(&source, &inside_source), &mut |_| {}).expect_err("reject destination inside source");
        assert!(error.contains("must be outside the source vault"));
        assert!(!source.join("notebooks").exists());
    }

    #[cfg(unix)]
    #[test]
    fn follows_links_before_parent_traversal() {
        let root = TempDir::new("obsidian-destination-link");
        let nested = root.path().join("other/child");
        fs::create_dir_all(&nested).expect("create linked directory");
        std::os::unix::fs::symlink(&nested, root.path().join("link")).expect("create directory link");

        let dest = resolved_destination(&root.path().join("link/missing/../../notebooks")).expect("resolve through link");
        assert_eq!(dest, nested.parent().unwrap().canonicalize().unwrap().join("notebooks"));
    }

    #[test]
    fn dry_run_skips_existing_notebook_through_a_missing_parent_segment() {
        let root = TempDir::new("obsidian-dry-run-parent");
        let source = root.path().join("Vault");
        fs::create_dir(&source).expect("create vault");
        fs::write(source.join("Note.md"), "hello").expect("write note");
        let dest = root.path().join("notebooks");
        let notebook = import_vault(&ObsidianOptions::new(&source, &dest), &mut |_| {}).expect("first import").notebook.expect("imported notebook");
        let mut options = ObsidianOptions::new(&source, root.path().join("missing/../notebooks"));
        options.existing = Existing::Skip;
        options.dry_run = true;

        let report = import_vault(&options, &mut |_| {}).expect("dry run");

        assert!(report.dry_run);
        assert_eq!(report.notebooks_made, 0);
        assert_eq!(report.skipped.len(), 1);
        assert_eq!(report.skipped[0].reason, "already in the destination");
        assert!(notebook.is_dir());
        assert!(!root.path().join("missing").exists());
    }

    #[test]
    fn incomplete_replacement_names_skipped_notes_and_keeps_previous_notebook() {
        let root = TempDir::new("obsidian-incomplete-replacement");
        let source = root.path().join("Vault");
        let dest = root.path().join("notebooks");
        fs::create_dir(&source).expect("create vault");
        fs::write(source.join("Note.md"), "original").expect("write note");
        let mut options = ObsidianOptions::new(&source, &dest);
        let notebook = import_vault(&options, &mut |_| {}).expect("first import").notebook.expect("imported notebook");
        fs::write(notebook.join("original-data"), b"keep this").expect("previous data");
        fs::File::create(source.join("Oversized.md")).expect("create note").set_len(MAX_NOTE_BYTES + 1).expect("size note");
        options.existing = Existing::Replace;

        let error = import_vault(&options, &mut |_| {}).expect_err("incomplete replacement");

        assert!(error.contains("Oversized.md") && error.contains("too large to read"), "{error}");
        assert_eq!(fs::read(notebook.join("original-data")).expect("previous data"), b"keep this");
        assert_eq!(fs::read_dir(&dest).expect("destination").filter_map(Result::ok).filter(|entry| entry.path().is_dir()).count(), 1);
    }

    #[test]
    fn failed_publish_restores_the_previous_notebook() {
        let root = TempDir::new("obsidian-replace-rollback");
        let original = root.path().join("original");
        fs::create_dir(&original).expect("create original");
        fs::write(original.join("original-data"), b"keep this").expect("original data");
        let absent = root.path().join("not-written");

        let error = publish_replacement(root.path(), &original, &absent).expect_err("missing staged import");

        assert!(error.contains("previous notebook was restored"));
        assert_eq!(fs::read(original.join("original-data")).expect("previous data"), b"keep this");
        assert_eq!(fs::read_dir(root.path()).expect("destination").count(), 1);
    }
}
