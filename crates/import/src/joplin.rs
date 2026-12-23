//! Joplin `.jex` archive importer (layer L3).
//!
//! A `.jex` file is an uncompressed POSIX tar archive containing `<id>.md` item files
//! (notes, notebooks/folders, resources, tags) and `resources/<id>[.ext]` binary blobs.
//! The source archive is only ever read.
//!
//! A notebook that fails to write is recorded in the report's skipped list and the import
//! continues with the next notebook, so one bad notebook never drops the whole run's report.
//! Folders that no root can reach (a parent cycle, for example) are imported as top-level
//! notebooks rather than dropped, and folder nesting past `MAX_FOLDER_DEPTH` is reported
//! as skipped instead of recursing without bound.

use crate::{Existing, Skipped, child_by_title, clean_title, reads_right_to_left};
use notecraft_formats::markdown::{self, Block, Span};
use notecraft_formats::render::{blocks_to_html, blocks_to_markdown};
use notecraft_model::id::new_id;
use notecraft_model::names::safe_file_name;
use notecraft_model::text::Dir;
use notecraft_model::{NodeKind, PageFormat};
use notecraft_store::assets::{MAX_ASSET_BYTES, MediaKind};
use notecraft_store::tree::{child_dirs, read_node};
use notecraft_store::{Settings, assets, ops, page};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How deep folder nesting may go inside a notebook. Deeper folders are reported as
/// skipped. This also bounds every walk over the planned tree, which recurses per level.
const MAX_FOLDER_DEPTH: usize = 64;
const RECOVERED_ROOT_MARKER: &str = ".notecraft-joplin-recovered";
const PARTIAL_NOTEBOOK_MARKER: &str = ".notecraft-joplin-partial";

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
            let mut reasons: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
            for s in &self.skipped {
                reasons.entry(s.reason.as_str()).or_default().push(&s.label);
            }
            for (reason, labels) in reasons {
                writeln!(f, "    {} x {reason}", labels.len())?;
                for label in labels {
                    writeln!(f, "      - {label}")?;
                }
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

#[derive(Clone, Copy, Debug)]
struct ResourceLoc {
    offset: u64,
    size: u64,
}

#[derive(Default)]
struct ArchiveIndex {
    folders: HashMap<String, JoplinFolder>,
    notes: Vec<JoplinNote>,
    resources: HashMap<String, JoplinResource>,
    resource_locs: HashMap<String, ResourceLoc>,
}

/// Imports a Joplin `.jex` archive into `options.dest`.
pub fn import_jex(options: &JoplinOptions, progress: &mut dyn FnMut(&JoplinEvent)) -> Result<JoplinReport, String> {
    let started = Instant::now();
    if !options.source.is_file() {
        return Err(format!("the Joplin archive {} does not exist", options.source.display()));
    }
    let index = read_jex_index(&options.source)?;
    if index.notes.is_empty() {
        return Err(format!("no notes were found in {}", options.source.display()));
    }

    let settings = Settings::default_location();
    let mut report = JoplinReport { dry_run: options.dry_run, ..JoplinReport::default() };

    let mut plan = build_plan(&options.source, options, &index);
    progress(&JoplinEvent::Found { notebooks: plan.notebooks.len(), notes: plan.total_notes, resources: index.resource_locs.len() });

    if plan.total_notes == 0 {
        if plan.skipped.is_empty() {
            return Err(format!("no matching notes were found in {}", options.source.display()));
        }
        let omissions = plan.skipped.iter().map(|skip| format!("{}: {}", skip.label, skip.reason)).collect::<Vec<_>>().join("; ");
        return Err(format!("no matching notes were found in {}; {omissions}", options.source.display()));
    }
    report.skipped.append(&mut plan.skipped);

    let mut archive_file = if options.dry_run {
        None
    } else {
        Some(File::open(&options.source).map_err(|e| format!("could not open {}: {e}", options.source.display()))?)
    };

    // Snapshot pre-existing notebooks before creating any new ones in this run.
    let pre_existing: HashMap<String, ExistingNotebook> = plan
        .notebooks
        .iter()
        .filter_map(|nb| {
            let key = nb.title.to_lowercase();
            let matched = nb.recovered_root.as_deref().and_then(|id| {
                child_dirs(&options.dest).into_iter().find(|path| {
                    read_node(path).is_some_and(|n| n.kind == NodeKind::Notebook && n.title == nb.title) && owns_recovered_root(path, id)
                })
            });
            matched.or_else(|| child_by_title(&options.dest, &nb.title, NodeKind::Notebook)).and_then(|path| {
                let node = read_node(&path)?;
                Some((key, ExistingNotebook { path, id: node.id }))
            })
        })
        .collect();

    let mut note_index = 0usize;
    for nb in &plan.notebooks {
        if options.cancelled.as_ref().is_some_and(|c| c.load(Ordering::Relaxed)) {
            report.cancelled = true;
            break;
        }
        let existing = pre_existing.get(&nb.title.to_lowercase());
        // One notebook failing must not stop the archive or drop the report of the
        // notebooks that already imported: record it as skipped and carry on.
        if let Err(err) =
            import_notebook(options, &settings, nb, existing, &index, archive_file.as_mut(), &mut note_index, plan.total_notes, &mut report, progress)
        {
            report.skipped.push(Skipped { label: nb.title.clone(), reason: format!("could not be imported: {err}"), file: None });
        }
    }

    report.elapsed = started.elapsed();
    progress(&JoplinEvent::Done);
    Ok(report)
}

fn read_jex_index(path: &Path) -> Result<ArchiveIndex, String> {
    let file = File::open(path).map_err(|e| format!("could not open {}: {e}", path.display()))?;
    let mut archive = tar::Archive::new(file);
    let entries = archive.entries().map_err(|e| format!("could not read tar archive {}: {e}", path.display()))?;

    let mut index = ArchiveIndex::default();
    for entry in entries {
        let mut entry = entry.map_err(|e| format!("corrupt tar entry in {}: {e}", path.display()))?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let entry_path = entry.path().map_err(|e| format!("invalid path in {}: {e}", path.display()))?.to_string_lossy().replace('\\', "/");
        let norm = entry_path.strip_prefix("./").unwrap_or(&entry_path);

        if let Some(rest) = norm.strip_prefix("resources/") {
            let res_id = resource_id_from_path(rest);
            if !res_id.is_empty() {
                index.resource_locs.insert(res_id, ResourceLoc { offset: entry.raw_file_position(), size: entry.size() });
            }
        } else if !norm.contains('/') && norm.to_lowercase().ends_with(".md") {
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).map_err(|e| format!("could not read {norm}: {e}"))?;
            let text = String::from_utf8_lossy(&bytes);
            parse_item(&text, &mut index);
        }
    }
    Ok(index)
}

fn read_resource_bytes(file: &mut File, loc: ResourceLoc) -> Result<Vec<u8>, String> {
    if loc.size > MAX_ASSET_BYTES {
        return Err(format!("resource exceeds maximum asset size ({} bytes)", loc.size));
    }
    let len = usize::try_from(loc.size).map_err(|_| "resource size overflows memory".to_string())?;
    file.seek(SeekFrom::Start(loc.offset)).map_err(|e| format!("could not seek resource: {e}"))?;
    let mut buf = vec![0u8; len];
    file.read_exact(&mut buf).map_err(|e| format!("could not read resource: {e}"))?;
    Ok(buf)
}

fn resource_id_from_path(name: &str) -> String {
    let file = name.rsplit('/').next().unwrap_or(name);
    match file.split_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem.to_string(),
        _ => file.to_string(),
    }
}

fn parse_item(raw: &str, data: &mut ArchiveIndex) {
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
    /// Matching notes omitted at the depth cap; never replace an existing notebook with this plan.
    incomplete: bool,
    /// Stable source folder identity for a newly promoted, previously unreachable root.
    recovered_root: Option<String>,
}

enum PlannedNode {
    Section { title: String, notes: Vec<JoplinNote> },
    Group { title: String, children: Vec<PlannedNode> },
}

struct Plan {
    notebooks: Vec<PlannedNotebook>,
    total_notes: usize,
    /// Folders left out while planning, for example ones nested too deeply.
    skipped: Vec<Skipped>,
}

fn matches_only(only: &[String], text: &str) -> bool {
    if only.is_empty() {
        return true;
    }
    let lower = text.to_lowercase();
    only.iter().any(|w| lower.contains(&w.to_lowercase()))
}

fn build_plan(source: &Path, options: &JoplinOptions, data: &ArchiveIndex) -> Plan {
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
    let mut skipped: Vec<Skipped> = Vec::new();
    // Folders no root can reach, such as a parent cycle, would otherwise be dropped
    // with their notes and no word in the report. Treat them as top-level folders.
    let mut top_folders = children_by_parent.get("").cloned().unwrap_or_default();
    let ordinary_roots = top_folders.len();
    top_folders.extend(unreached_roots(data, &children_by_parent));

    if let Some(nb_title) = &options.notebook {
        let mut nodes = Vec::new();
        for fid in &top_folders {
            if let Some(node) =
                build_folder_node(fid, data, &children_by_parent, &notes_by_folder, &options.only, nb_title, 1, &mut Vec::new(), &mut skipped)
            {
                nodes.push(node);
            }
        }
        let filtered_orphans: Vec<JoplinNote> =
            orphan_notes.into_iter().filter(|n| matches_only(&options.only, &n.title) || matches_only(&options.only, nb_title)).collect();
        if !filtered_orphans.is_empty() {
            nodes.push(PlannedNode::Section { title: "Notes".to_string(), notes: filtered_orphans });
        }
        if !nodes.is_empty() || !skipped.is_empty() {
            notebooks.push(PlannedNotebook {
                title: clean_title(nb_title, "Joplin import"),
                nodes,
                incomplete: !skipped.is_empty(),
                recovered_root: None,
            });
        }
    } else {
        let mut recovered = Vec::new();
        for (root_index, fid) in top_folders.iter().enumerate() {
            let skipped_before = skipped.len();
            let Some(folder) = data.folders.get(fid) else { continue };
            let nb_title = clean_title(&folder.title, "Joplin notebook");
            let mut nodes = Vec::new();
            if let Some(child_ids) = children_by_parent.get(fid) {
                for cid in child_ids {
                    // A promoted self-parent is the notebook itself, not one of its children.
                    if cid == fid {
                        continue;
                    }
                    if let Some(node) = build_folder_node(
                        cid,
                        data,
                        &children_by_parent,
                        &notes_by_folder,
                        &options.only,
                        &nb_title,
                        1,
                        &mut vec![fid.clone()],
                        &mut skipped,
                    ) {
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
            let incomplete = skipped.len() != skipped_before;
            // An omitted-only notebook still reserves its legacy title; otherwise a later
            // colliding root can accidentally replace the earlier root on a rerun.
            if !nodes.is_empty() || incomplete {
                let nb = PlannedNotebook { title: nb_title, nodes, incomplete, recovered_root: (root_index >= ordinary_roots).then(|| fid.clone()) };
                if root_index < ordinary_roots {
                    notebooks.push(nb);
                } else {
                    recovered.push(nb);
                }
            }
        }
        if !orphan_notes.is_empty() {
            let fallback = source.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Joplin import".to_string());
            let nb_title = clean_title(&fallback, "Joplin import");
            let filtered: Vec<JoplinNote> =
                orphan_notes.into_iter().filter(|n| matches_only(&options.only, &n.title) || matches_only(&options.only, &nb_title)).collect();
            if !filtered.is_empty() {
                notebooks.push(PlannedNotebook {
                    title: nb_title,
                    nodes: vec![PlannedNode::Section { title: "Notes".to_string(), notes: filtered }],
                    incomplete: false,
                    recovered_root: None,
                });
            }
        }
        // The merge-base plan assigned names to ordinary roots and the unattached-note
        // fallback first. Newly recovered folders must not steal any of those titles.
        notebooks.extend(recovered);
    }

    // Ensure every planned notebook in this run has a distinct title within MAX_TITLE
    // so a notebook created earlier in the run is never confused with a pre-existing one.
    let mut seen_titles: HashSet<String> = HashSet::new();
    for nb in &mut notebooks {
        let base = nb.title.clone();
        let mut candidate = base.clone();
        let mut n = 2usize;
        while !seen_titles.insert(candidate.to_lowercase()) {
            let suffix = format!(" ({n})");
            let max_base = ops::MAX_TITLE.saturating_sub(suffix.chars().count());
            let shortened: String = base.chars().take(max_base).collect();
            candidate = format!("{}{suffix}", shortened.trim_end());
            n += 1;
        }
        nb.title = candidate;
    }

    // Reserve titles above, but do not produce empty notebook folders for omitted-only plans.
    notebooks.retain(|nb| !nb.nodes.is_empty());
    let total_notes = notebooks.iter().map(|nb| count_notes(&nb.nodes)).sum();
    Plan { notebooks, total_notes, skipped }
}

/// One folder from each part of the folder graph that no root can reach, in title
/// order, to be imported as a top-level folder. A parent cycle is the usual cause:
/// every folder in it has a parent, so none of them is keyed as a root.
fn unreached_roots(data: &ArchiveIndex, children_by_parent: &HashMap<String, Vec<String>>) -> Vec<String> {
    let mut covered: HashSet<String> = HashSet::new();
    let mut stack: Vec<String> = children_by_parent.get("").cloned().unwrap_or_default();
    while let Some(fid) = stack.pop() {
        if covered.insert(fid.clone())
            && let Some(children) = children_by_parent.get(&fid)
        {
            stack.extend(children.iter().cloned());
        }
    }
    let mut unreached: Vec<&JoplinFolder> = data.folders.values().filter(|f| !covered.contains(&f.id)).collect();
    unreached.sort_by(|a, b| a.title.cmp(&b.title).then_with(|| a.id.cmp(&b.id)));
    let mut roots = Vec::new();
    for folder in unreached {
        if covered.contains(&folder.id) {
            continue;
        }
        // A leaf can sort before the cycle it hangs from. Starting at that leaf
        // would make it a second top-level notebook when its ancestor is visited.
        // Follow parent links to the cycle and choose one deterministic member.
        let mut trail: Vec<&JoplinFolder> = Vec::new();
        let mut positions: HashMap<&str, usize> = HashMap::new();
        let mut current = folder;
        let root = loop {
            if let Some(start) = positions.insert(current.id.as_str(), trail.len()) {
                break trail[start..]
                    .iter()
                    .copied()
                    .min_by(|a, b| a.title.cmp(&b.title).then_with(|| a.id.cmp(&b.id)))
                    .unwrap_or(current)
                    .id
                    .clone();
            }
            trail.push(current);
            let Some(parent) = data.folders.get(&current.parent_id) else { break current.id.clone() };
            current = parent;
        };
        roots.push(root.clone());
        let mut stack = vec![root];
        while let Some(fid) = stack.pop() {
            if covered.insert(fid.clone())
                && let Some(children) = children_by_parent.get(&fid)
            {
                stack.extend(children.iter().cloned());
            }
        }
    }
    roots.sort_by(|a, b| {
        let a_folder = &data.folders[a];
        let b_folder = &data.folders[b];
        a_folder.title.cmp(&b_folder.title).then_with(|| a.cmp(b))
    });
    roots
}

/// Count matching notes below an omitted folder. Keep only the suffix of the
/// ancestor-title text that could complete a filter, so very deep chains do not
/// build an unbounded path string at each step.
fn count_subtree_notes(
    fid: &str,
    data: &ArchiveIndex,
    children_by_parent: &HashMap<String, Vec<String>>,
    notes_by_folder: &HashMap<String, Vec<JoplinNote>>,
    only: &[String],
    ancestor_match_text: &str,
    ancestors: &[String],
) -> usize {
    let filters: Vec<_> = only.iter().map(|w| w.to_lowercase()).collect();
    let limit = filters.iter().map(String::len).max().unwrap_or(0);
    let matches = |text: &str| filters.is_empty() || filters.iter().any(|w| text.contains(w));
    let suffix = |text: &str| {
        let mut start = text.len().saturating_sub(limit);
        while !text.is_char_boundary(start) {
            start += 1;
        }
        text[start..].to_owned()
    };
    let initial = ancestor_match_text.to_lowercase();
    // A long cycle may reach the depth cap before the back edge. The omitted
    // count must not follow that edge into folders already planned above it.
    let mut seen: HashSet<String> = ancestors.iter().cloned().collect();
    let mut stack = vec![(fid.to_string(), matches(&initial), suffix(&initial))];
    let mut total = 0;
    while let Some((id, inherited_match, tail)) = stack.pop() {
        if !seen.insert(id.clone()) {
            continue;
        }
        let Some(folder) = data.folders.get(&id) else { continue };
        let (matched, tail) = if inherited_match {
            (true, String::new())
        } else {
            let combined = format!("{tail} {}", clean_title(&folder.title, "Section").to_lowercase());
            (matches(&combined), suffix(&combined))
        };
        if let Some(notes) = notes_by_folder.get(&id) {
            total += notes.iter().filter(|n| matched || matches(&n.title.to_lowercase())).count();
        }
        if let Some(children) = children_by_parent.get(&id) {
            stack.extend(children.iter().cloned().map(|child| (child, matched, tail.clone())));
        }
    }
    total
}

#[allow(clippy::too_many_arguments)]
fn build_folder_node(
    fid: &str,
    data: &ArchiveIndex,
    children_by_parent: &HashMap<String, Vec<String>>,
    notes_by_folder: &HashMap<String, Vec<JoplinNote>>,
    only: &[String],
    ancestor_match_text: &str,
    depth: usize,
    ancestors: &mut Vec<String>,
    skipped: &mut Vec<Skipped>,
) -> Option<PlannedNode> {
    let folder = data.folders.get(fid)?;
    let title = clean_title(&folder.title, "Section");
    if depth > MAX_FOLDER_DEPTH {
        let left_out = count_subtree_notes(fid, data, children_by_parent, notes_by_folder, only, ancestor_match_text, ancestors);
        let reason =
            if left_out == 1 { "nested too deeply, 1 note left out".to_string() } else { format!("nested too deeply, {left_out} notes left out") };
        if left_out > 0 {
            skipped.push(Skipped { label: title, reason, file: None });
        }
        return None;
    }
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
    ancestors.push(fid.to_string());
    for cid in child_ids {
        // A folder that is its own ancestor is a parent cycle. Its notes are
        // already planned at the level where the cycle was entered, so cut the
        // edge here instead of recursing round it for ever.
        if ancestors.iter().any(|a| a == cid) {
            continue;
        }
        if let Some(child) = build_folder_node(cid, data, children_by_parent, notes_by_folder, only, &combined, depth + 1, ancestors, skipped) {
            children.push(child);
        }
    }
    ancestors.pop();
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

struct ExistingNotebook {
    path: PathBuf,
    id: String,
}

fn marker_equals(path: &Path, marker: &str, expected: &str) -> bool {
    let mut value = String::new();
    File::open(path.join(marker)).and_then(|file| file.take(expected.len() as u64 + 1).read_to_string(&mut value)).is_ok() && value == expected
}

fn partial_marker(state: &str, title: &str) -> String {
    format!("{state}\n{title}")
}

fn write_partial_marker(path: &Path, state: &str, title: &str) -> Result<(), String> {
    page::write_atomic(&path.join(PARTIAL_NOTEBOOK_MARKER), &partial_marker(state, title))
        .map_err(|err| format!("could not record partial import at {}; recover or remove it before retrying: {err}", path.display()))
}

fn find_partial_notebook(dest: &Path, nb: &PlannedNotebook) -> Option<PathBuf> {
    let ready = partial_marker("ready", &nb.title);
    let truncated = partial_marker("truncated", &nb.title);
    child_dirs(dest).into_iter().find(|dir| {
        read_node(dir).is_some_and(|n| n.kind == NodeKind::Notebook && n.title.starts_with("Joplin partial "))
            && (marker_equals(dir, PARTIAL_NOTEBOOK_MARKER, &ready) || (nb.incomplete && marker_equals(dir, PARTIAL_NOTEBOOK_MARKER, &truncated)))
    })
}

fn owns_recovered_root(path: &Path, root: &str) -> bool {
    marker_equals(path, RECOVERED_ROOT_MARKER, root)
}

#[allow(clippy::too_many_arguments)]
fn import_notebook(
    options: &JoplinOptions,
    settings: &Settings,
    nb: &PlannedNotebook,
    existing: Option<&ExistingNotebook>,
    index: &ArchiveIndex,
    archive_file: Option<&mut File>,
    note_index: &mut usize,
    total_notes: usize,
    report: &mut JoplinReport,
    progress: &mut dyn FnMut(&JoplinEvent),
) -> Result<(), String> {
    let existing_path = existing.map(|notebook| notebook.path.as_path());
    // A recovered root did not participate in title matching before this feature.
    // A title collision alone cannot establish ownership. Keep is an explicit
    // request to import beside the existing notebook; never silently skip or replace it.
    if let (Some(existing), Some(root)) = (existing_path, nb.recovered_root.as_deref())
        && options.existing != Existing::Keep
        && !owns_recovered_root(existing, root)
    {
        return Err("recovered source folder has the same title as an unrelated notebook; use Keep or a different destination".to_string());
    }

    // A previous complete-but-unpublished or same-title truncated copy is
    // recoverable, not a benign Skip. Keep explicitly requests another copy.
    if options.existing != Existing::Keep
        && let Some(partial) = find_partial_notebook(&options.dest, nb)
    {
        return Err(format!("a previous partial import is retained at {}; recover or remove it before retrying, or use Keep", partial.display()));
    }

    if existing_path.is_some() && options.existing == Existing::Skip {
        report.skipped.push(Skipped { label: nb.title.clone(), reason: "already in the destination".to_string(), file: None });
        return Ok(());
    }

    if existing_path.is_some() && options.existing == Existing::Replace && nb.incomplete {
        report.skipped.push(Skipped {
            label: nb.title.clone(),
            reason: "replacement withheld because matching notes are nested too deeply; original kept".to_string(),
            file: None,
        });
        return Ok(());
    }

    if options.dry_run {
        report.notebooks_made += 1;
        dry_run_nodes(&nb.nodes, note_index, total_notes, report, progress);
        return Ok(());
    }

    // Write the new notebook first (create_notebook picks a unique folder when existing_path
    // is still on disk). For Existing::Replace, keep the original intact until all writes
    // complete without error or cancellation, and keep counts local until committed.
    // Never expose an unfinished notebook under the final display title. If cleanup
    // fails or the process stops, the next default Skip cannot mistake it for a
    // completed import. The ordinary slug is retained for finished notebooks.
    let pending_title = clean_title(&format!("Joplin partial {}: {}", new_id(), nb.title), "Joplin partial import");
    let nb_dir = ops::create_notebook_with_initial_title(&options.dest, &nb.title, &pending_title, Some(options.format), settings)
        .map_err(|e| e.to_string())?;
    let mut nb_report = JoplinReport::default();
    let write_res = write_nodes(options, settings, &nb_dir, &nb.nodes, index, archive_file, note_index, total_notes, &mut nb_report, progress);

    if let Err(err) = write_res {
        if let Err(cleanup) = ops::delete_node(&options.dest, &nb_dir) {
            return Err(format!("{err}; could not remove partial notebook at {}: {cleanup}", nb_dir.display()));
        }
        return Err(err);
    }

    if nb_report.cancelled {
        report.cancelled = true;
        if let Err(cleanup) = ops::delete_node(&options.dest, &nb_dir) {
            return Err(format!("cancelled; could not remove partial notebook at {}: {cleanup}", nb_dir.display()));
        }
        return Ok(());
    }

    if nb.incomplete {
        write_partial_marker(&nb_dir, "truncated", &nb.title)?;
        // Salvage the in-limit notes, but a later complete import must not match
        // this notebook by the finished title.
        report.skipped.push(Skipped {
            label: nb.title.clone(),
            reason: format!("partial import retained at {}; retry with a shallower hierarchy", nb_dir.display()),
            file: None,
        });
    } else {
        // Record a completed but not-yet-published copy, so a failed title write
        // or retirement cannot cause an unintentional duplicate on retry.
        write_partial_marker(&nb_dir, "ready", &nb.title)?;
        if let Some(root) = &nb.recovered_root {
            page::write_atomic(&nb_dir.join(RECOVERED_ROOT_MARKER), root)
                .map_err(|e| format!("could not record recovered notebook identity at {}: {e}", nb_dir.display()))?;
        }
        // Do not retire whichever notebook happens to occupy the path after
        // a lengthy write. Revalidate the original instance and recovered ID.
        if let Some(orig) = existing
            && options.existing == Existing::Replace
            && (!read_node(&orig.path).is_some_and(|node| node.kind == NodeKind::Notebook && node.id == orig.id)
                || nb.recovered_root.as_deref().is_some_and(|root| !owns_recovered_root(&orig.path, root)))
        {
            return Err(format!("original notebook changed during import; completed replacement retained at {}", nb_dir.display()));
        }
        ops::set_title(&nb_dir, &nb.title)
            .map_err(|e| format!("could not publish completed notebook at {}; recover it before retrying: {e}", nb_dir.display()))?;

        if let Some(orig) = existing
            && options.existing == Existing::Replace
        {
            let id = &orig.id;
            let orig = orig.path.as_path();
            // Keep the completed replacement available if retiring the original fails.
            // Avoid another normal-title match on a later Skip.
            if let Err(err) = ops::delete_node_if_id(&options.dest, orig, id) {
                return Err(match ops::set_title(&nb_dir, &pending_title) {
                    Ok(()) => format!("could not retire original notebook: {err}; replacement retained at {}", nb_dir.display()),
                    Err(rename) => format!(
                        "could not retire original notebook: {err}; replacement at {} could not be marked partial: {rename}",
                        nb_dir.display()
                    ),
                });
            }
            // A completed published notebook no longer needs its recovery marker.
            let _ = fs::remove_file(nb_dir.join(PARTIAL_NOTEBOOK_MARKER));
            if nb_dir != orig && !orig.exists() {
                let _ = fs::rename(&nb_dir, orig);
            }
        } else {
            let _ = fs::remove_file(nb_dir.join(PARTIAL_NOTEBOOK_MARKER));
        }
    }

    report.notebooks_made += 1;
    report.sections_imported += nb_report.sections_imported;
    report.pages += nb_report.pages;
    report.images += nb_report.images;
    report.files += nb_report.files;
    report.missing_resources += nb_report.missing_resources;
    report.rtl_pages += nb_report.rtl_pages;
    Ok(())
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
    index: &ArchiveIndex,
    mut archive_file: Option<&mut File>,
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
                    write_note(options, settings, &section_dir, note, index, archive_file.as_deref_mut(), report)?;
                }
            }
            PlannedNode::Group { title, children } => {
                let group_dir =
                    ops::create_node(parent_dir, title, NodeKind::SectionGroup, Some(options.format), settings).map_err(|e| e.to_string())?;
                write_nodes(options, settings, &group_dir, children, index, archive_file.as_deref_mut(), note_index, total_notes, report, progress)?;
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
    index: &ArchiveIndex,
    archive_file: Option<&mut File>,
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

    let mut blocks = markdown::parse(&raw_body);
    let mut attached: HashMap<String, String> = HashMap::new();
    rewrite_block_resources(&mut blocks, index, archive_file, &page_dir, &mut attached, report);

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

fn resolve_resource_dest(
    dest: &str,
    index: &ArchiveIndex,
    archive_file: Option<&mut File>,
    page_dir: &Path,
    attached: &mut HashMap<String, String>,
    report: &mut JoplinReport,
) -> Option<String> {
    let id = dest.strip_prefix(":/")?;
    if id.is_empty() {
        return None;
    }
    if let Some(saved) = attached.get(id) {
        return Some(saved.clone());
    }
    let Some(loc) = index.resource_locs.get(id).copied() else {
        // Only count as missing when the archive declared a resource for this ID;
        // note-to-note links also use `:/<id>` and are left intact without warning.
        if index.resources.contains_key(id) {
            report.missing_resources += 1;
        }
        return None;
    };
    let Some(file) = archive_file else {
        report.missing_resources += 1;
        return None;
    };
    let Ok(bytes) = read_resource_bytes(file, loc) else {
        report.missing_resources += 1;
        return None;
    };
    let filename = resource_filename(id, index.resources.get(id));
    match assets::attach_bytes(page_dir, &filename, &bytes) {
        Ok(rel) => {
            if assets::media_kind(&filename) == MediaKind::Image {
                report.images += 1;
            } else {
                report.files += 1;
            }
            attached.insert(id.to_string(), rel.clone());
            Some(rel)
        }
        Err(_) => {
            report.missing_resources += 1;
            None
        }
    }
}

fn rewrite_spans_resources(
    spans: &mut [Span],
    index: &ArchiveIndex,
    mut archive_file: Option<&mut File>,
    page_dir: &Path,
    attached: &mut HashMap<String, String>,
    report: &mut JoplinReport,
) {
    for span in spans {
        if let Some(target) = span.link.as_deref()
            && let Some(rel) = resolve_resource_dest(target, index, archive_file.as_deref_mut(), page_dir, attached, report)
        {
            span.link = Some(rel);
        }
        if let Some(target) = span.image.as_deref()
            && let Some(rel) = resolve_resource_dest(target, index, archive_file.as_deref_mut(), page_dir, attached, report)
        {
            span.image = Some(rel);
        }
    }
}

fn rewrite_block_resources(
    blocks: &mut [Block],
    index: &ArchiveIndex,
    mut archive_file: Option<&mut File>,
    page_dir: &Path,
    attached: &mut HashMap<String, String>,
    report: &mut JoplinReport,
) {
    for block in blocks {
        match block {
            Block::Heading { spans, .. } | Block::Paragraph(spans, _) | Block::Item { spans, .. } | Block::Quote(spans, _) => {
                rewrite_spans_resources(spans, index, archive_file.as_deref_mut(), page_dir, attached, report);
            }
            Block::Table { head, rows, .. } => {
                for cell in head {
                    rewrite_spans_resources(cell, index, archive_file.as_deref_mut(), page_dir, attached, report);
                }
                for row in rows {
                    for cell in row {
                        rewrite_spans_resources(cell, index, archive_file.as_deref_mut(), page_dir, attached, report);
                    }
                }
            }
            Block::Image { src, .. } => {
                if let Some(rel) = resolve_resource_dest(src, index, archive_file.as_deref_mut(), page_dir, attached, report) {
                    *src = rel;
                }
            }
            Block::Code { .. } | Block::MathBlock(..) | Block::Rule(_) | Block::Drawing { .. } => {}
        }
    }
}
