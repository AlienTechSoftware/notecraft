//! Joplin `.jex` archive importer (layer L3).
//!
//! A `.jex` file is an uncompressed POSIX tar archive containing `<id>.md` item files
//! (notes, notebooks/folders, resources, tags) and `resources/<id>[.ext]` binary blobs.
//! The source archive is only ever read.

use crate::{Existing, Skipped, child_by_title, clean_title, reads_right_to_left};
use notecraft_formats::markdown;
use notecraft_formats::render::{blocks_to_html, blocks_to_markdown};
use notecraft_model::names::safe_file_name;
use notecraft_model::text::Dir;
use notecraft_model::{NodeKind, PageFormat};
use notecraft_store::assets::MediaKind;
use notecraft_store::{Settings, assets, ops, page};
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct JoplinOptions {
    pub source: PathBuf,
    pub dest: PathBuf,
    pub format: PageFormat,
    pub dry_run: bool,
    pub existing: Existing,
    pub only: Vec<String>,
    pub notebook: Option<String>,
    pub cancelled: Option<Arc<AtomicBool>>,
}

impl JoplinOptions {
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
pub struct JoplinReport {
    pub dry_run: bool,
    pub notebooks_made: usize,
    pub sections_imported: usize,
    pub pages: usize,
    pub images: usize,
    pub files: usize,
    pub missing_resources: usize,
    pub rtl_pages: usize,
    pub skipped: Vec<Skipped>,
    pub cancelled: bool,
    pub elapsed: Duration,
}

impl fmt::Display for JoplinReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mode = if self.dry_run { " (dry run, nothing written)" } else { "" };
        writeln!(f, "Joplin import{mode}")?;
        writeln!(f, "  notebooks made: {}  sections: {}  pages: {}", self.notebooks_made, self.sections_imported, self.pages)?;
        writeln!(f, "  pictures: {}  attached files: {}  right-to-left pages: {}", self.images, self.files, self.rtl_pages)?;
        if self.missing_resources > 0 {
            writeln!(f, "  missing resources: {}", self.missing_resources)?;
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

#[derive(Clone, Debug)]
pub enum JoplinEvent<'a> {
    Found { notebooks: usize, notes: usize, resources: usize },
    Note { index: usize, total: usize, title: &'a str },
    Done,
}

#[derive(Clone, Debug)]
struct JoplinFolder {
    id: String,
    title: String,
    parent_id: String,
}

#[derive(Clone, Debug)]
struct JoplinNote {
    title: String,
    body: String,
    parent_id: String,
    is_todo: bool,
    todo_completed: bool,
}

#[derive(Clone, Debug)]
struct JoplinResource {
    title: String,
    filename: String,
    file_extension: String,
}

#[derive(Default)]
struct ArchiveData {
    folders: HashMap<String, JoplinFolder>,
    notes: Vec<JoplinNote>,
    resources: HashMap<String, JoplinResource>,
    blobs: HashMap<String, Vec<u8>>,
}

/// Imports a Joplin `.jex` archive into `options.dest`.
pub fn import_jex(options: &JoplinOptions, progress: &mut dyn FnMut(&JoplinEvent)) -> Result<JoplinReport, String> {
    let started = Instant::now();
    if !options.source.is_file() {
        return Err(format!("the Joplin archive {} does not exist", options.source.display()));
    }
    let data = read_jex_archive(&options.source)?;
    if data.notes.is_empty() {
        return Err(format!("no notes were found in {}", options.source.display()));
    }

    let settings = Settings::default_location();
    let mut report = JoplinReport { dry_run: options.dry_run, ..JoplinReport::default() };

    let plan = build_plan(&options.source, options, &data);
    progress(&JoplinEvent::Found { notebooks: plan.notebooks.len(), notes: plan.total_notes, resources: data.blobs.len() });

    if plan.total_notes == 0 {
        return Err(format!("no matching notes were found in {}", options.source.display()));
    }

    let mut note_index = 0usize;
    for nb in &plan.notebooks {
        if options.cancelled.as_ref().is_some_and(|c| c.load(Ordering::Relaxed)) {
            report.cancelled = true;
            break;
        }
        import_notebook(options, &settings, nb, &data, &mut note_index, plan.total_notes, &mut report, progress)?;
    }

    report.elapsed = started.elapsed();
    progress(&JoplinEvent::Done);
    Ok(report)
}

fn read_jex_archive(path: &Path) -> Result<ArchiveData, String> {
    let file = File::open(path).map_err(|e| format!("could not open {}: {e}", path.display()))?;
    let mut archive = tar::Archive::new(file);
    let entries = archive.entries().map_err(|e| format!("could not read tar archive {}: {e}", path.display()))?;

    let mut data = ArchiveData::default();
    for entry in entries {
        let mut entry = entry.map_err(|e| format!("corrupt tar entry in {}: {e}", path.display()))?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let entry_path = entry.path().map_err(|e| format!("invalid path in {}: {e}", path.display()))?.to_string_lossy().replace('\\', "/");
        let norm = entry_path.strip_prefix("./").unwrap_or(&entry_path);

        if let Some(rest) = norm.strip_prefix("resources/") {
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).map_err(|e| format!("could not read {norm}: {e}"))?;
            let res_id = resource_id_from_path(rest);
            if !res_id.is_empty() {
                data.blobs.insert(res_id, bytes);
            }
        } else if !norm.contains('/') && norm.to_lowercase().ends_with(".md") {
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).map_err(|e| format!("could not read {norm}: {e}"))?;
            let text = String::from_utf8_lossy(&bytes);
            parse_item(&text, &mut data);
        }
    }
    Ok(data)
}

fn resource_id_from_path(name: &str) -> String {
    let file = name.rsplit('/').next().unwrap_or(name);
    match file.split_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem.to_string(),
        _ => file.to_string(),
    }
}

fn parse_item(raw: &str, data: &mut ArchiveData) {
    let normalized = raw.replace("\r\n", "\n");
    let trimmed = normalized.trim_end_matches('\n');
    let lines: Vec<&str> = trimmed.split('\n').collect();

    // Joplin metadata is a contiguous block of `key: value` lines at the bottom of the file.
    let mut meta_start = lines.len();
    for (idx, line) in lines.iter().enumerate().rev() {
        if line.is_empty() {
            meta_start = idx + 1;
            break;
        }
        if parse_kv_line(line).is_none() {
            return;
        }
        meta_start = idx;
    }

    let mut meta: HashMap<String, String> = HashMap::new();
    for line in &lines[meta_start..] {
        if let Some((k, v)) = parse_kv_line(line) {
            meta.insert(k.to_string(), v.to_string());
        }
    }

    let Some(id) = meta.get("id").filter(|s| !s.is_empty()).cloned() else { return };
    let Some(kind) = meta.get("type_").and_then(|s| s.trim().parse::<u32>().ok()) else { return };

    // Content before the metadata block (trim trailing blank separator lines).
    let content_end = if meta_start > 0 && lines[meta_start - 1].is_empty() { meta_start - 1 } else { meta_start };
    let content_lines = &lines[..content_end];
    let title = content_lines.first().copied().unwrap_or("").trim().to_string();
    let body = if content_lines.len() > 2 && content_lines[1].is_empty() {
        content_lines[2..].join("\n")
    } else if content_lines.len() > 1 {
        content_lines[1..].join("\n")
    } else {
        String::new()
    };

    let parent_id = meta.get("parent_id").cloned().unwrap_or_default();
    match kind {
        1 => {
            let is_todo = meta.get("is_todo").is_some_and(|v| v.trim() == "1");
            let todo_completed = meta.get("todo_completed").is_some_and(|v| v.trim() != "0" && !v.trim().is_empty());
            data.notes.push(JoplinNote { title, body, parent_id, is_todo, todo_completed });
        }
        2 => {
            data.folders.insert(id.clone(), JoplinFolder { id, title, parent_id });
        }
        4 => {
            let filename = meta.get("filename").cloned().unwrap_or_default();
            let file_extension = meta.get("file_extension").cloned().unwrap_or_default();
            data.resources.insert(id, JoplinResource { title, filename, file_extension });
        }
        _ => {}
    }
}

fn parse_kv_line(line: &str) -> Option<(&str, &str)> {
    let (key, val) = line.split_once(':')?;
    if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    Some((key, val.strip_prefix(' ').unwrap_or(val)))
}

struct PlannedNotebook {
    title: String,
    nodes: Vec<PlannedNode>,
}

enum PlannedNode {
    Section { title: String, notes: Vec<JoplinNote> },
    Group { title: String, children: Vec<PlannedNode> },
}

struct Plan {
    notebooks: Vec<PlannedNotebook>,
    total_notes: usize,
}

fn matches_only(only: &[String], text: &str) -> bool {
    if only.is_empty() {
        return true;
    }
    let lower = text.to_lowercase();
    only.iter().any(|w| lower.contains(&w.to_lowercase()))
}

fn build_plan(source: &Path, options: &JoplinOptions, data: &ArchiveData) -> Plan {
    let mut children_by_parent: HashMap<String, Vec<String>> = HashMap::new();
    for folder in data.folders.values() {
        let key = if data.folders.contains_key(&folder.parent_id) { folder.parent_id.clone() } else { String::new() };
        children_by_parent.entry(key).or_default().push(folder.id.clone());
    }
    for ids in children_by_parent.values_mut() {
        ids.sort_by(|a, b| {
            let ta = data.folders.get(a).map(|f| f.title.as_str()).unwrap_or("");
            let tb = data.folders.get(b).map(|f| f.title.as_str()).unwrap_or("");
            ta.cmp(tb)
        });
    }

    let mut notes_by_folder: HashMap<String, Vec<JoplinNote>> = HashMap::new();
    let mut orphan_notes: Vec<JoplinNote> = Vec::new();
    for note in &data.notes {
        if data.folders.contains_key(&note.parent_id) {
            notes_by_folder.entry(note.parent_id.clone()).or_default().push(note.clone());
        } else {
            orphan_notes.push(note.clone());
        }
    }

    let mut notebooks: Vec<PlannedNotebook> = Vec::new();
    let top_folders = children_by_parent.get("").cloned().unwrap_or_default();

    if let Some(nb_title) = &options.notebook {
        let mut nodes = Vec::new();
        for fid in &top_folders {
            if let Some(node) = build_folder_node(fid, data, &children_by_parent, &notes_by_folder, &options.only, nb_title) {
                nodes.push(node);
            }
        }
        let filtered_orphans: Vec<JoplinNote> =
            orphan_notes.into_iter().filter(|n| matches_only(&options.only, &n.title) || matches_only(&options.only, nb_title)).collect();
        if !filtered_orphans.is_empty() {
            nodes.push(PlannedNode::Section { title: "Notes".to_string(), notes: filtered_orphans });
        }
        if !nodes.is_empty() {
            notebooks.push(PlannedNotebook { title: clean_title(nb_title, "Joplin import"), nodes });
        }
    } else {
        for fid in &top_folders {
            let Some(folder) = data.folders.get(fid) else { continue };
            let nb_title = clean_title(&folder.title, "Joplin notebook");
            let mut nodes = Vec::new();
            if let Some(child_ids) = children_by_parent.get(fid) {
                for cid in child_ids {
                    if let Some(node) = build_folder_node(cid, data, &children_by_parent, &notes_by_folder, &options.only, &nb_title) {
                        nodes.push(node);
                    }
                }
            }
            let direct: Vec<JoplinNote> = notes_by_folder
                .get(fid)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter(|n| matches_only(&options.only, &n.title) || matches_only(&options.only, &nb_title))
                .collect();
            if !direct.is_empty() {
                nodes.push(PlannedNode::Section { title: "Notes".to_string(), notes: direct });
            }
            if !nodes.is_empty() {
                notebooks.push(PlannedNotebook { title: nb_title, nodes });
            }
        }
        if !orphan_notes.is_empty() {
            let fallback = source.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Joplin import".to_string());
            let nb_title = clean_title(&fallback, "Joplin import");
            let filtered: Vec<JoplinNote> =
                orphan_notes.into_iter().filter(|n| matches_only(&options.only, &n.title) || matches_only(&options.only, &nb_title)).collect();
            if !filtered.is_empty() {
                notebooks
                    .push(PlannedNotebook { title: nb_title, nodes: vec![PlannedNode::Section { title: "Notes".to_string(), notes: filtered }] });
            }
        }
    }

    let total_notes = notebooks.iter().map(|nb| count_notes(&nb.nodes)).sum();
    Plan { notebooks, total_notes }
}

fn build_folder_node(
    fid: &str,
    data: &ArchiveData,
    children_by_parent: &HashMap<String, Vec<String>>,
    notes_by_folder: &HashMap<String, Vec<JoplinNote>>,
    only: &[String],
    ancestor_match_text: &str,
) -> Option<PlannedNode> {
    let folder = data.folders.get(fid)?;
    let title = clean_title(&folder.title, "Section");
    let combined = format!("{ancestor_match_text} {title}");
    let direct: Vec<JoplinNote> = notes_by_folder
        .get(fid)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|n| matches_only(only, &n.title) || matches_only(only, &combined))
        .collect();

    let child_ids = children_by_parent.get(fid).map(Vec::as_slice).unwrap_or(&[]);
    if child_ids.is_empty() {
        if direct.is_empty() {
            return None;
        }
        return Some(PlannedNode::Section { title, notes: direct });
    }

    let mut children = Vec::new();
    for cid in child_ids {
        if let Some(child) = build_folder_node(cid, data, children_by_parent, notes_by_folder, only, &combined) {
            children.push(child);
        }
    }
    if !direct.is_empty() {
        children.push(PlannedNode::Section { title: "Notes".to_string(), notes: direct });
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

#[allow(clippy::too_many_arguments)]
fn import_notebook(
    options: &JoplinOptions,
    settings: &Settings,
    nb: &PlannedNotebook,
    data: &ArchiveData,
    note_index: &mut usize,
    total_notes: usize,
    report: &mut JoplinReport,
    progress: &mut dyn FnMut(&JoplinEvent),
) -> Result<(), String> {
    if options.dry_run {
        report.notebooks_made += 1;
        dry_run_nodes(&nb.nodes, note_index, total_notes, report, progress);
        return Ok(());
    }

    if let Some(existing) = child_by_title(&options.dest, &nb.title, NodeKind::Notebook) {
        match options.existing {
            Existing::Skip => {
                report.skipped.push(Skipped { label: nb.title.clone(), reason: "already in the destination".to_string(), file: None });
                return Ok(());
            }
            Existing::Replace => {
                ops::delete_node(&options.dest, &existing).map_err(|e| e.to_string())?;
            }
            Existing::Keep => {}
        }
    }

    let nb_dir = ops::create_notebook(&options.dest, &nb.title, Some(options.format), settings).map_err(|e| e.to_string())?;
    report.notebooks_made += 1;
    write_nodes(options, settings, &nb_dir, &nb.nodes, data, note_index, total_notes, report, progress)
}

fn dry_run_nodes(
    nodes: &[PlannedNode],
    note_index: &mut usize,
    total_notes: usize,
    report: &mut JoplinReport,
    progress: &mut dyn FnMut(&JoplinEvent),
) {
    for node in nodes {
        match node {
            PlannedNode::Section { notes, .. } => {
                report.sections_imported += 1;
                for note in notes {
                    *note_index += 1;
                    report.pages += 1;
                    progress(&JoplinEvent::Note { index: *note_index, total: total_notes, title: &note.title });
                }
            }
            PlannedNode::Group { children, .. } => dry_run_nodes(children, note_index, total_notes, report, progress),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn write_nodes(
    options: &JoplinOptions,
    settings: &Settings,
    parent_dir: &Path,
    nodes: &[PlannedNode],
    data: &ArchiveData,
    note_index: &mut usize,
    total_notes: usize,
    report: &mut JoplinReport,
    progress: &mut dyn FnMut(&JoplinEvent),
) -> Result<(), String> {
    for node in nodes {
        if options.cancelled.as_ref().is_some_and(|c| c.load(Ordering::Relaxed)) {
            report.cancelled = true;
            return Ok(());
        }
        match node {
            PlannedNode::Section { title, notes } => {
                let section_dir =
                    ops::create_node(parent_dir, title, NodeKind::Section, Some(options.format), settings).map_err(|e| e.to_string())?;
                report.sections_imported += 1;
                for note in notes {
                    if options.cancelled.as_ref().is_some_and(|c| c.load(Ordering::Relaxed)) {
                        report.cancelled = true;
                        return Ok(());
                    }
                    *note_index += 1;
                    progress(&JoplinEvent::Note { index: *note_index, total: total_notes, title: &note.title });
                    write_note(options, settings, &section_dir, note, data, report)?;
                }
            }
            PlannedNode::Group { title, children } => {
                let group_dir =
                    ops::create_node(parent_dir, title, NodeKind::SectionGroup, Some(options.format), settings).map_err(|e| e.to_string())?;
                write_nodes(options, settings, &group_dir, children, data, note_index, total_notes, report, progress)?;
            }
        }
    }
    Ok(())
}

fn write_note(
    options: &JoplinOptions,
    settings: &Settings,
    section_dir: &Path,
    note: &JoplinNote,
    data: &ArchiveData,
    report: &mut JoplinReport,
) -> Result<(), String> {
    let title = clean_title(&note.title, "Untitled page");
    let page_dir = ops::create_node(section_dir, &title, NodeKind::Page, Some(options.format), settings).map_err(|e| e.to_string())?;
    report.pages += 1;

    let mut raw_body = note.body.clone();
    if note.is_todo {
        let mark = if note.todo_completed { "- [x] " } else { "- [ ] " };
        let trimmed = raw_body.trim_start();
        if !trimmed.starts_with("- [ ] ") && !trimmed.starts_with("- [x] ") && !trimmed.starts_with("- [X] ") {
            if raw_body.is_empty() {
                raw_body = format!("{mark}{title}");
            } else {
                raw_body = format!("{mark}{raw_body}");
            }
        }
    }

    let rewritten = rewrite_resource_links(&raw_body, data, &page_dir, report);
    let blocks = markdown::parse(&rewritten);
    let rtl = reads_right_to_left(&title, &blocks);
    let rendered = match options.format {
        PageFormat::Html => blocks_to_html(&blocks),
        PageFormat::Cmgfm => blocks_to_markdown(&blocks),
    };
    page::save_body(&page_dir, &rendered).map_err(|e| e.to_string())?;
    if rtl {
        page::set_direction(&page_dir, Some(Dir::Rtl)).map_err(|e| e.to_string())?;
        report.rtl_pages += 1;
    }
    Ok(())
}

fn resource_filename(id: &str, res: Option<&JoplinResource>) -> String {
    let raw = match res {
        Some(r) if !r.filename.trim().is_empty() => r.filename.trim().to_string(),
        Some(r) if !r.title.trim().is_empty() => {
            let t = r.title.trim();
            if !r.file_extension.is_empty() && !t.contains('.') { format!("{t}.{}", r.file_extension.trim_start_matches('.')) } else { t.to_string() }
        }
        Some(r) if !r.file_extension.is_empty() => format!("{id}.{}", r.file_extension.trim_start_matches('.')),
        _ => id.to_string(),
    };
    safe_file_name(&raw)
}

fn rewrite_resource_links(body: &str, data: &ArchiveData, page_dir: &Path, report: &mut JoplinReport) -> String {
    let mut out = String::with_capacity(body.len());
    let mut attached: HashMap<String, String> = HashMap::new();
    let mut rest = body;

    while let Some(pos) = rest.find(":/") {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + 2..];
        let id_len = after.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'-' || *b == b'_').count();
        if id_len == 0 {
            out.push_str(":/");
            rest = after;
            continue;
        }
        let id = &after[..id_len];
        if let Some(saved) = attached.get(id) {
            out.push_str(saved);
            rest = &after[id_len..];
            continue;
        }
        if let Some(bytes) = data.blobs.get(id) {
            let filename = resource_filename(id, data.resources.get(id));
            match assets::attach_bytes(page_dir, &filename, bytes) {
                Ok(rel) => {
                    if assets::media_kind(&filename) == MediaKind::Image {
                        report.images += 1;
                    } else {
                        report.files += 1;
                    }
                    attached.insert(id.to_string(), rel.clone());
                    out.push_str(&rel);
                }
                Err(_) => {
                    report.missing_resources += 1;
                    out.push_str(":/");
                    out.push_str(id);
                }
            }
        } else {
            // Could be a note-to-note link or missing resource; leave intact.
            out.push_str(":/");
            out.push_str(id);
        }
        rest = &after[id_len..];
    }
    out.push_str(rest);
    out
}
