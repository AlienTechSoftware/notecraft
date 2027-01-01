//! The command registry. One `CommandSpec` per user-visible action.

use crate::error::EngineError;
use crate::session::Session;
use notecraft_model::{Dir, NodeColor, NodeKind, PageFormat};
use notecraft_store::backup::{self, Snapshot};
use notecraft_store::check::Report;
use notecraft_store::page::Page;
use notecraft_store::page::Version;
use notecraft_store::recycle::Recycled;
use notecraft_store::tags::Tagged;
use notecraft_store::tree::Reread;
use notecraft_store::{StoreError, assets, check, ops, page, page_templates, recycle, search, tags, tree};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub type Params = BTreeMap<String, String>;

pub const RIBBON_LAYOUT_KEY: &str = "ribbon_layout";
/// Draw > Draw with Touch (issue #667): "true" when a finger draws with the tool in hand,
/// "false" when only a pen draws and a finger moves the page. Absent until it is chosen.
pub const DRAW_WITH_TOUCH_KEY: &str = "draw_with_touch";

/// The saved preference for the ribbon's command layout.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub enum RibbonLayout {
    #[default]
    Classic,
    Simplified,
}

impl RibbonLayout {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "classic" => Some(Self::Classic),
            "simplified" => Some(Self::Simplified),
            _ => None,
        }
    }

    pub fn as_setting(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Simplified => "simplified",
        }
    }
}

#[derive(Debug)]
pub enum Output {
    Voice(crate::VoiceEffect),
    None,
    Path(PathBuf),
    Text(String),
    Page(Page),
    Versions(Vec<Version>),
    Recycled(Vec<Recycled>),
    /// Notebook backups (issue #552), newest first.
    Backups(Vec<Snapshot>),
    Hits(Vec<search::Ranked>),
    Tagged(Vec<Tagged>),
    Report(Report),
    Count(usize),
    /// Spoken words found in approved transcripts, and the recordings with none (issue #550).
    Spoken(notecraft_store::spoken::Found),
}

pub struct CommandSpec {
    pub id: &'static str,
    pub label: &'static str,
    /// Parameters, one per line: `name (required|optional): meaning`.
    pub params: &'static str,
    /// True if the command can change the notebook tree. It notes what it changed with
    /// `Session::touched`, which is read again afterwards; when it notes nothing, everything is.
    pub changes_tree: bool,
    pub run: fn(&mut Session, &Params) -> Result<Output, EngineError>,
}

/// True when running this command would read or write a host path the caller
/// supplied, outside the notebooks folder: a folder to create, export, back up
/// or write a task into, a file to read or attach, a notebook to open from
/// elsewhere, or the machine's cloud folders. Only the local window (and the
/// local command line) may do that; automation and headless callers are
/// confined to the notebooks folder. Checked by the session before dispatch.
pub(crate) fn host_path_command(id: &str, p: &Params) -> bool {
    let given = |key: &str| p.get(key).is_some_and(|v| !v.trim().is_empty());
    match id {
        "notebook.create" => given("folder"),
        "cloud.folders" | "export.write" | "backup.now" | "backup.list" | "backup.restore" | "calendar.events" | "task.create" | "page.attach"
        | "page.transcript" | "notebook.open" | "notebook.close" => true,
        _ => false,
    }
}

fn req<'a>(p: &'a Params, key: &'static str) -> Result<&'a str, EngineError> {
    p.get(key).map(String::as_str).ok_or(EngineError::MissingParam(key))
}

fn opt_format(p: &Params) -> Result<Option<PageFormat>, EngineError> {
    match p.get("format").map(|f| f.trim()).filter(|f| !f.is_empty()) {
        Some(f) => Ok(Some(PageFormat::parse(f)?)),
        None => Ok(None),
    }
}

/// What a new notebook starts with, the way OneNote does it: one section and one empty page.
/// Microsoft's accessibility documentation describes a new notebook as getting a section named
/// "New Section 1" and one empty, unnamed page. The page itself carries no title: this is
/// only the word shown in its place, the same one `tree::UNTITLED_PAGE` falls back to
/// everywhere else a page with nothing typed in it is displayed.
pub const FIRST_SECTION: &str = "New Section 1";

fn notebook_create(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    // Issue #730: a notebook can be made in another folder, such as a cloud folder, and is then
    // opened from there like any notebook kept outside the notebooks folder.
    let folder = match p.get("folder").map(|f| f.trim()).filter(|f| !f.is_empty()) {
        Some(f) => {
            let folder = PathBuf::from(f);
            if !folder.is_absolute() || !folder.is_dir() {
                return Err(EngineError::BadParam(format!("folder must be an existing folder given by its full path: {f}")));
            }
            Some(folder)
        }
        None => None,
    };
    let dir = ops::create_notebook(folder.as_deref().unwrap_or(s.root()), req(p, "name")?, opt_format(p)?, &s.settings)?;
    if p.get("empty").map(String::as_str) != Some("true") {
        let section = ops::create_node(&dir, FIRST_SECTION, NodeKind::Section, None, &s.settings)?;
        ops::create_untitled_page(&section, None, None, &s.settings)?;
    }
    if folder.is_some() {
        return Ok(Output::Path(s.open_notebook(&dir)?));
    }
    s.touched(&dir, Reread::Below);
    Ok(Output::Path(dir))
}

/// The cloud storage folders found on this machine (issue #730), one per line:
/// the provider's id, its name, the folder's label and its path, separated by tabs.
fn cloud_folders(_s: &mut Session, _p: &Params) -> Result<Output, EngineError> {
    let found = notecraft_store::cloud::detect(&notecraft_store::cloud::Env::current());
    let lines: Vec<String> = found.iter().map(|f| format!("{}\t{}\t{}\t{}", f.provider.id(), f.provider.name(), f.label, f.path.display())).collect();
    Ok(Output::Text(lines.join("\n")))
}

fn node_create(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let parent = s.resolve(req(p, "parent")?)?;
    let made = node_create_in(s, p, &parent)?;
    // The nodes beside it may have been numbered again to make room.
    s.touched(&parent, Reread::Children);
    Ok(Output::Path(made))
}

fn node_create_in(s: &Session, p: &Params, parent: &Path) -> Result<PathBuf, EngineError> {
    let kind = NodeKind::parse(req(p, "kind")?).ok_or_else(|| EngineError::BadParam("kind must be section-group, section or page".into()))?;
    let order = match p.get("order").map(|o| o.trim()).filter(|o| !o.is_empty()) {
        Some(o) => Some(o.parse::<u32>().map_err(|_| EngineError::BadParam("order must be a whole number".into()))?),
        None => None,
    };
    let title = p.get("title").map(|t| t.trim()).filter(|t| !t.is_empty());
    // A section group or section always needs a real title. A page does not: leaving
    // `title` out (or blank) creates it untitled, the "Add Page" case.
    // A new page in a section that has a template for its new pages starts from it (issue
    // #519), in the place asked for. A template no longer there gives a blank page as before.
    // A subpage, made under a page, starts from the template of the section it is in.
    let section = parent.ancestors().find(|a| tree::read_node(a).is_some_and(|n| n.kind != NodeKind::Page)).map(Path::to_path_buf);
    let template = (kind == NodeKind::Page && title.is_none() && p.get("format").is_none_or(|f| f.trim().is_empty()))
        .then(|| section.filter(|d| tree::read_node(d).is_some_and(|n| n.kind == NodeKind::Section)).and_then(|d| ops::default_template(&d)))
        .flatten()
        .and_then(|id| page_templates::find(s.root(), &id));
    if let Some(template) = template {
        let page = page_templates::new_page(&template, parent, &s.settings)?;
        if let Some(order) = order {
            let before = tree::children(parent).into_iter().find(|(d, n)| *d != page && n.kind == NodeKind::Page && n.order >= order);
            return Ok(ops::place_node(&page, parent, before.as_ref().map(|(d, _)| d.as_path()))?);
        }
        return Ok(page);
    }
    match title {
        Some(title) => Ok(ops::create_node_at(parent, title, kind, opt_format(p)?, &s.settings, order)?),
        None if kind == NodeKind::Page => Ok(ops::create_untitled_page(parent, opt_format(p)?, order, &s.settings)?),
        None => Err(EngineError::MissingParam("title")),
    }
}

/// The template a section's new pages start from (issue #519): `template` is one
/// `page.templates` lists, or left out to clear it.
fn section_merge(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let into = s.resolve(req(p, "into")?)?;
    let source = s.resolve(req(p, "path")?)?;
    let merged = ops::merge_section(&source, &into)?;
    touched_beside(s, &source);
    s.touched(&into, Reread::Children);
    // Where each page went, by its folder's name in the section it left and the one it went to,
    // so a caller holding its own spelling of the two sections can follow them.
    let name = |p: &std::path::Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let moved: Vec<[String; 2]> = merged.moved.iter().map(|(from, to)| [name(from), name(to)]).collect();
    Ok(Output::Text(serde_json::json!({ "into": into, "moved": moved }).to_string()))
}

fn section_set_template(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let section = s.resolve(req(p, "path")?)?;
    let template = p.get("template").map(|t| t.trim()).filter(|t| !t.is_empty());
    if let Some(id) = template
        && page_templates::find(s.root(), id).is_none()
    {
        return Err(EngineError::BadParam(format!("there is no template {id}; page.templates lists them")));
    }
    ops::set_default_template(&section, template)?;
    Ok(Output::Text(template.map_or_else(|| "no template for new pages".to_string(), |t| format!("new pages start from {t}"))))
}

/// Notes that a command changed the nodes `node` is among, or was.
fn touched_beside(s: &mut Session, node: &Path) {
    s.touched(node.parent().unwrap_or(node), Reread::Children);
}

/// Notes that a command put `from` where `to` is: both the nodes it left and the ones it is among.
fn touched_move(s: &mut Session, from: &Path, to: PathBuf) -> Result<Output, EngineError> {
    touched_beside(s, from);
    touched_beside(s, &to);
    Ok(Output::Path(to))
}

fn node_demote(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let path = s.resolve(req(p, "path")?)?;
    let made = ops::make_subpage(&path)?;
    touched_move(s, &path, made)
}

fn node_promote(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let path = s.resolve(req(p, "path")?)?;
    let made = ops::promote_subpage(&path)?;
    touched_move(s, &path, made)
}

fn node_move(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let path = s.resolve(req(p, "path")?)?;
    let moved = ops::move_node(&path, &s.resolve(req(p, "to")?)?)?;
    touched_move(s, &path, moved)
}

fn node_place(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let path = s.resolve(req(p, "path")?)?;
    let before = p.get("before").filter(|b| !b.trim().is_empty()).map(|b| s.resolve(b)).transpose()?;
    // A notebook goes among the open notebooks, wherever each is kept: the window's own order.
    if notecraft_store::tree::read_node(&path).is_some_and(|n| n.kind == NodeKind::Notebook) {
        let placed = s.place_notebook(&path, before.as_deref())?;
        s.touched_nothing();
        return Ok(Output::Path(placed));
    }
    let placed = ops::place_node(&path, &s.resolve(req(p, "to")?)?, before.as_deref())?;
    touched_move(s, &path, placed)
}

fn node_copy(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let copy = ops::copy_node(&s.resolve(req(p, "path")?)?, &s.resolve(req(p, "to")?)?)?;
    touched_beside(s, &copy);
    Ok(Output::Path(copy))
}

fn export_prepare(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    s.export = None;
    let node = s.resolve(req(p, "path")?)?;
    let snapshot_path = p.get("snapshot_path").map(|path| s.resolve(path)).transpose()?;
    let snapshot = match (snapshot_path.as_deref(), p.get("body")) {
        (Some(path), Some(body)) => Some(notecraft_store::export::Snapshot { path, body, ink: p.get("ink").map(String::as_str) }),
        (None, None) => None,
        _ => return Err(EngineError::BadParam("snapshot_path and body must be supplied together".into())),
    };
    let prepared = notecraft_store::export::prepare(&node, snapshot)?;
    let summary = serde_json::json!({
        "title": prepared.title, "pages": prepared.pages, "bytes": prepared.bytes,
        "files": prepared.files, "formats": prepared.formats,
        "dependencies": prepared.dependencies, "externalLinks": prepared.warnings,
    });
    s.export = Some(prepared);
    Ok(Output::Text(summary.to_string()))
}

fn export_write(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let prepared = s.export.as_ref().ok_or_else(|| EngineError::BadParam("review an export before writing it".into()))?;
    Ok(Output::Path(prepared.write(std::path::Path::new(req(p, "folder")?))?))
}

fn export_cancel(s: &mut Session, _p: &Params) -> Result<Output, EngineError> {
    s.export = None;
    Ok(Output::None)
}

fn page_templates_list(s: &mut Session, _p: &Params) -> Result<Output, EngineError> {
    Ok(Output::Text(page_templates::describe(&page_templates::list(s.root()))))
}

fn page_from_template(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let parent = s.resolve(req(p, "parent")?)?;
    let id = req(p, "template")?;
    let template =
        page_templates::find(s.root(), id).ok_or_else(|| EngineError::BadParam(format!("there is no template {id}; page.templates lists them")))?;
    let calendar = calendar_options(p)?;
    let page = page_templates::new_page_with(&template, &parent, &s.settings, calendar.as_ref())?;
    s.touched(&parent, Reread::Children);
    Ok(Output::Path(page))
}

/// The month, week start, colours and layout a calendar template is asked for, over this month
/// in the default style. `None` when none of them is given.
fn calendar_options(p: &Params) -> Result<Option<page_templates::CalendarOptions>, EngineError> {
    let given = |key: &str| p.get(key).map(|v| v.trim()).filter(|v| !v.is_empty());
    if ["year", "month", "week_start", "first_month", "style", "layout", "size"].iter().all(|k| given(k).is_none()) {
        return Ok(None);
    }
    let bad = |key: &str, value: &str| EngineError::BadParam(format!("{key} cannot be {value}"));
    let mut options = page_templates::CalendarOptions::now();
    if let Some(v) = given("year") {
        options.year = v.parse().ok().filter(|y| (1..=9999).contains(y)).ok_or_else(|| bad("year", v))?;
    }
    if let Some(v) = given("month") {
        options.month = v.parse().ok().filter(|m| (1..=12).contains(m)).ok_or_else(|| bad("month", v))?;
    }
    if let Some(v) = given("week_start") {
        options.week_start = v.parse().ok().filter(|d| *d < 7).ok_or_else(|| bad("week_start", v))?;
    }
    if let Some(v) = given("style") {
        options.style = page_templates::CalendarStyle::parse(v).ok_or_else(|| bad("style", v))?;
    }
    if let Some(v) = given("layout") {
        options.layout = Some(page_templates::CalendarLayout::parse(v).ok_or_else(|| bad("layout", v))?);
    }
    if let Some(v) = given("size") {
        options.size = page_templates::CalendarSize::parse(v).ok_or_else(|| bad("size", v))?;
    }
    if let Some(v) = given("first_month") {
        options.first_month = Some(v.parse().ok().filter(|m| (1..=12).contains(m)).ok_or_else(|| bad("first_month", v))?);
    }
    Ok(Some(options))
}

/// Insert > Month Calendar and Year Calendar (owner, 2026-12-29): a calendar put into a page that
/// is already there, after the block `after` or at its end.
fn page_insert_calendar(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let path = s.resolve(req(p, "path")?)?;
    let kind = match req(p, "kind")?.trim() {
        "month" => page_templates::CalendarInsert::Month,
        "year" => page_templates::CalendarInsert::Year,
        other => return Err(EngineError::BadParam(format!("kind cannot be {other}; give month or year"))),
    };
    let after = match p.get("after").map(|v| v.trim()).filter(|v| !v.is_empty()) {
        None => None,
        Some(v) => Some(v.parse::<usize>().map_err(|_| EngineError::BadParam(format!("after cannot be {v}")))?),
    };
    let options = calendar_options(p)?.unwrap_or_else(page_templates::CalendarOptions::now);
    let first = page_templates::calendar_insert_into(&path, after, kind, &options, &page_templates::CalendarNames::default())?;
    Ok(Output::Text(format!("calendar at block {first}")))
}

fn page_insert_object(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let path = s.resolve(req(p, "path")?)?;
    let kind = req(p, "kind")?.trim().to_string();
    let after = match p.get("after").map(|v| v.trim()).filter(|v| !v.is_empty()) {
        None => None,
        Some(v) => Some(v.parse::<usize>().map_err(|_| EngineError::BadParam(format!("after cannot be {v}")))?),
    };
    let at = notecraft_store::objects::insert_into(&path, after, &kind)?;
    Ok(Output::Text(format!("{kind} at block {at}")))
}

fn page_save_template(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let page = s.resolve(req(p, "path")?)?;
    Ok(Output::Path(page_templates::save(s.root(), &page, req(p, "name")?)?))
}

fn page_remove_template(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let id = req(p, "template")?;
    page_templates::remove(s.root(), id)?;
    Ok(Output::Text(format!("removed {id}")))
}

fn node_move_up(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let page = ops::move_page(&s.resolve(req(p, "path")?)?, true)?;
    touched_beside(s, &page);
    Ok(Output::Path(page))
}

fn node_renumber(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let section = s.resolve(req(p, "path")?)?;
    ops::renumber_children(&section)?;
    s.touched(&section, Reread::Children);
    Ok(Output::Path(section))
}

fn node_move_down(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let page = ops::move_page(&s.resolve(req(p, "path")?)?, false)?;
    touched_beside(s, &page);
    Ok(Output::Path(page))
}

fn node_color(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let path = s.resolve(req(p, "path")?)?;
    let raw = req(p, "color")?.trim();
    let color = if raw.is_empty() || raw == "none" || raw == "default" {
        None
    } else {
        Some(
            NodeColor::parse(raw)
                .ok_or_else(|| EngineError::BadParam(format!("color must be none or one of: {}", NodeColor::ALL.map(|c| c.id()).join(", "))))?,
        )
    };
    ops::set_color(&path, color)?;
    s.touched(&path, Reread::Itself);
    Ok(Output::None)
}

fn node_delete(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let path = s.resolve(req(p, "path")?)?;
    let mut ancestor = path.as_path();
    let notebook = loop {
        if tree::read_node(ancestor).is_some_and(|node| node.kind == NodeKind::Notebook) {
            break ancestor.to_path_buf();
        }
        ancestor = ancestor.parent().ok_or_else(|| EngineError::BadParam("that node is not inside a notebook".into()))?;
    };
    let reviewed = match p.get("disposition").map(String::as_str) {
        None => None,
        Some("recycle") => Some(recycle::Disposition::Recycle),
        Some("permanent") => Some(recycle::Disposition::Permanent),
        Some(_) => return Err(EngineError::BadParam("disposition must be recycle or permanent".into())),
    };
    let count = recycle::delete_reviewed(&notebook, &path, reviewed)?;
    s.touched(&path, Reread::Below);
    Ok(Output::Count(count))
}

fn recycle_list(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let notebook = s.resolve(req(p, "notebook")?)?;
    Ok(Output::Recycled(recycle::list(&notebook)?))
}

fn recycle_restore(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let notebook = s.resolve(req(p, "notebook")?)?;
    let restored = recycle::restore(&notebook, req(p, "id")?)?;
    s.touched(&restored, Reread::Below);
    Ok(Output::None)
}

fn recycle_purge(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let notebook = s.resolve(req(p, "notebook")?)?;
    recycle::purge(&notebook, req(p, "id")?)?;
    // The bin is not part of the tree.
    s.touched_nothing();
    Ok(Output::None)
}

/// The backup folder: `folder` when given, else the one chosen in the settings.
fn backup_folder(s: &Session, p: &Params) -> Result<PathBuf, EngineError> {
    match p.get("folder").map(|f| f.trim()).filter(|f| !f.is_empty()) {
        Some(folder) => Ok(PathBuf::from(folder)),
        None => backup::Config::read(&s.settings).folder.ok_or(EngineError::MissingParam("folder")),
    }
}

/// File > Info > Back Up Now (issue #552): every open notebook, or the one asked for.
fn backup_now(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let folder = backup_folder(s, p)?;
    let config = backup::Config::read(&s.settings);
    let keep = match p.get("keep").map(|k| k.trim()).filter(|k| !k.is_empty()) {
        Some(k) => k.parse::<usize>().map_err(|_| EngineError::BadParam("keep must be a whole number".into()))?,
        None => config.keep,
    };
    let notebooks: Vec<PathBuf> = match p.get("notebook").filter(|n| !n.trim().is_empty()) {
        Some(n) => vec![s.resolve(n)?],
        None => s.tree().iter().filter(|n| n.info.kind == NodeKind::Notebook).map(|n| n.path.clone()).collect(),
    };
    if notebooks.is_empty() {
        return Err(EngineError::BadParam("there are no notebooks to back up".into()));
    }
    let mut made = Vec::new();
    let mut failed = Vec::new();
    let mut not_removed = Vec::new();
    for outcome in backup::run(&notebooks, &folder, keep, config.every_hours, false) {
        if let Err(why) = outcome.pruned {
            not_removed.push(format!("{}: {why}", outcome.title));
        }
        match outcome.result {
            Ok(Some(snapshot)) => made.push(snapshot),
            Ok(None) => {}
            Err(why) => failed.push(format!("{}: {why}", outcome.title)),
        }
    }
    if !failed.is_empty() {
        Err(EngineError::BadParam(format!("backed up {} of {} notebooks; {}", made.len(), notebooks.len(), failed.join("; "))))
    } else if !not_removed.is_empty() {
        // The backups were made; only the old ones are still there.
        Err(EngineError::BadParam(format!("backed up {} notebooks, but old backups could not be removed: {}", made.len(), not_removed.join("; "))))
    } else {
        Ok(Output::Backups(made))
    }
}

fn backup_list(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let folder = backup_folder(s, p)?;
    match p.get("notebook").filter(|n| !n.trim().is_empty()) {
        Some(n) => Ok(Output::Backups(backup::list(&s.resolve(n)?, &folder)?)),
        None => Ok(Output::Backups(backup::list_all(&folder)?)),
    }
}

/// Copies something out of a backup without overwriting anything: a page, section or group
/// back into the open notebook it came from, or the whole backup as a new notebook.
fn backup_restore(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let snapshot = PathBuf::from(req(p, "backup")?);
    match p.get("node").map(|n| n.trim()).filter(|n| !n.is_empty()) {
        None => {
            let notebook = backup::restore_notebook(&snapshot, s.root())?;
            s.touched(&notebook, Reread::Below);
            Ok(Output::Path(notebook))
        }
        Some(node) => {
            let snap = backup::open(&snapshot)?;
            let live =
                s.tree().iter().find(|n| n.info.kind == NodeKind::Notebook && n.info.id == snap.notebook_id).map(|n| n.path.clone()).ok_or_else(
                    || EngineError::BadParam("the notebook this backup came from is not open; restore the whole backup as a notebook".into()),
                )?;
            let node = Path::new(node);
            let node = if node.is_absolute() { node.to_path_buf() } else { snap.notebook.join(node) };
            let copy = backup::restore_copy(&snapshot, &node, &live)?;
            touched_beside(s, &copy);
            Ok(Output::Path(copy))
        }
    }
}

fn node_title(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let path = s.resolve(req(p, "path")?)?;
    ops::set_title(&path, req(p, "title")?)?;
    s.touched(&path, Reread::Itself);
    Ok(Output::None)
}

/// Validate the target; the host owns native window creation.
fn window_new(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let path = match p.get("path").filter(|p| !p.is_empty()) {
        Some(path) => s.page_to_show(path)?,
        None => s.root().to_path_buf(),
    };
    Ok(Output::Path(path))
}

/// Quick Notes are ordinary durable pages, never scratch files or Welcome content.
fn window_quick_note(s: &mut Session, _p: &Params) -> Result<Output, EngineError> {
    let section = if let Some(path) = s.settings.get("quick_notes_section").filter(|p| !p.trim().is_empty()) {
        let path = s.resolve(&path)?;
        if !tree::read_node(&path).is_some_and(|n| n.kind == NodeKind::Section) {
            return Err(EngineError::BadParam(
                "Quick Notes destination must be a section. Choose an existing section in quick_notes_section.".into(),
            ));
        }
        path
    } else {
        let notebook = s.root().join("quick-notes");
        if !notebook.exists() {
            ops::create_notebook(s.root(), "Quick Notes", None, &s.settings)?;
            s.touched(&notebook, Reread::Below);
        }
        if !tree::read_node(&notebook).is_some_and(|n| n.kind == NodeKind::Notebook) {
            return Err(EngineError::BadParam("The Quick Notes notebook location is occupied by another file or folder.".into()));
        }
        let section = notebook.join("quick-notes");
        if !section.exists() {
            ops::create_node(&notebook, "Quick Notes", NodeKind::Section, None, &s.settings)?;
            s.touched(&notebook, Reread::Children);
        }
        if !tree::read_node(&section).is_some_and(|n| n.kind == NodeKind::Section) {
            return Err(EngineError::BadParam("The Quick Notes section location is occupied by another file or folder.".into()));
        }
        section
    };
    let page = ops::create_untitled_page(&section, None, None, &s.settings)?;
    s.touched(&section, Reread::Children);
    Ok(Output::Path(page))
}

fn page_load(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    Ok(Output::Page(page::load_page(&s.resolve(req(p, "path")?)?)?))
}

/// The meetings in a calendar file on one day (issue #283), one a line: when it starts, on the
/// clock the file gives (UTC, a named zone, or the day for a whole day), then its title. The
/// file is only read.
fn calendar_events(_s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let file = std::path::PathBuf::from(req(p, "file")?);
    let size = std::fs::metadata(&file).map_err(|e| EngineError::BadParam(format!("{}: {e}", file.display())))?.len();
    if size > 8 * 1024 * 1024 {
        return Err(EngineError::BadParam("the calendar file is too large".into()));
    }
    let text = std::fs::read(&file).map_err(|e| EngineError::BadParam(format!("{}: {e}", file.display())))?;
    let events = notecraft_formats::ics::parse(&String::from_utf8_lossy(&text));
    let day = match p.get("day") {
        Some(d) => notecraft_model::time::secs_from_iso(&format!("{}T00:00:00Z", d.trim()))
            .ok_or_else(|| EngineError::BadParam(format!("not a day: {d} (write it as 2026-11-23)")))?,
        None => (notecraft_model::time::now_secs() + i64::from(notecraft_model::time::local_offset())).div_euclid(86_400) * 86_400,
    };
    let offset = notecraft_model::time::local_offset();
    let lines: Vec<String> = notecraft_formats::ics::between(&events, day, day + 86_400, offset)
        .iter()
        .map(|o| {
            let at = match &o.start {
                notecraft_formats::ics::When::Utc(s) => notecraft_model::time::iso_from_secs(*s),
                notecraft_formats::ics::When::Local { secs, zone } => {
                    let iso = notecraft_model::time::iso_from_secs(*secs);
                    format!("{} {}", iso.trim_end_matches('Z'), zone.as_deref().unwrap_or("floating"))
                }
                notecraft_formats::ics::When::Day(d) => notecraft_model::time::iso_from_secs(d * 86_400).chars().take(10).collect(),
            };
            format!("{at}\t{}", events.get(o.event).map(|e| e.summary.as_str()).unwrap_or_default())
        })
        .collect();
    Ok(Output::Text(lines.join("\n")))
}

/// A file name for a task: the title's letters, digits, spaces, `-` and `_`, at most 60 of them.
fn task_file_name(title: &str) -> String {
    let kept: String = title.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { ' ' }).collect();
    let words: Vec<&str> = kept.split_whitespace().collect();
    let name: String = words.join(" ").chars().take(60).collect();
    if name.trim().is_empty() { "Task".to_string() } else { name.trim().to_string() }
}

/// Home > Follow-up Task (issue #551): a task from a note, written as a calendar task file
/// (`.ics`, a `VTODO`) in `folder`, with a link back to the page. Any task list that reads
/// calendar files takes it; NoteCraft signs in to nothing and sends nothing. The page itself is
/// not changed, so its To Do tags stay as they are.
fn task_create(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let page = s.resolve(req(p, "path")?)?;
    if tree::read_node(&page).is_none_or(|n| n.kind != NodeKind::Page) {
        return Err(EngineError::BadParam("a task is made from a page".into()));
    }
    let title = req(p, "title")?.trim().to_string();
    if title.is_empty() {
        return Err(EngineError::BadParam("a task needs a title".into()));
    }
    let due = match p.get("due").map(|d| d.trim()).filter(|d| !d.is_empty()) {
        Some(d) => {
            Some(notecraft_formats::ics::parse_date(d).ok_or_else(|| EngineError::BadParam(format!("not a day: {d} (write it as 2026-12-04)")))?)
        }
        None => None,
    };
    let mut roots = vec![s.root().to_path_buf()];
    roots.extend(s.opened_elsewhere().iter().cloned());
    let link = p.get("link").is_none_or(|l| l.trim() != "false");
    let url = if link { notecraft_store::links::page_uri(&roots, &page).unwrap_or_default() } else { String::new() };
    let notes = p.get("notes").map(|n| n.trim()).unwrap_or_default();
    // Most task lists show the notes and not the link, so the link is in the notes as well.
    let page_title = tree::read_node(&page).map(|n| n.title).filter(|t| !t.trim().is_empty()).unwrap_or_else(|| tree::UNTITLED_PAGE.to_string());
    let description = match (notes.is_empty(), url.is_empty()) {
        (_, true) => notes.to_string(),
        (true, false) => format!("From the NoteCraft page {page_title}: {url}"),
        (false, false) => format!("{notes}\n\nFrom the NoteCraft page {page_title}: {url}"),
    };
    let todo = notecraft_formats::ics::Todo {
        uid: format!("{}@notecraft", notecraft_model::id::new_id()),
        summary: title.clone(),
        description,
        url,
        due,
        stamp: notecraft_model::time::now_secs(),
    };
    let folder = PathBuf::from(req(p, "folder")?);
    std::fs::create_dir_all(&folder).map_err(|e| StoreError::io("create", &folder, e))?;
    let name = task_file_name(&title);
    let mut file = folder.join(format!("{name}.ics"));
    let mut n = 2;
    while file.exists() {
        file = folder.join(format!("{name}-{n}.ics"));
        n += 1;
    }
    std::fs::write(&file, notecraft_formats::ics::write_todo(&todo)).map_err(|e| StoreError::io("write", &file, e))?;
    Ok(Output::Path(file))
}

/// Everyone named as having changed a page in the open notebooks, with how many pages each
/// changed, then the pages nobody named (issue #292).
fn authors_list(s: &mut Session, _p: &Params) -> Result<Output, EngineError> {
    let pages = notecraft_store::authors::pages(&notecraft_store::tree::load_notebooks(s.root()));
    let (named, unknown) = notecraft_store::authors::names(&pages);
    let mut lines: Vec<String> = named.iter().map(|(name, n)| format!("{name}\t{n}")).collect();
    lines.push(format!("(unknown)\t{unknown}"));
    Ok(Output::Text(lines.join("\n")))
}

/// The pages one person changed, or with `author` left out the pages whose author is unknown.
fn authors_find(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let pages = notecraft_store::authors::pages(&notecraft_store::tree::load_notebooks(s.root()));
    let who = p.get("author").map(String::as_str).filter(|a| !a.trim().is_empty());
    let found = notecraft_store::authors::by(&pages, who);
    Ok(Output::Text(found.iter().map(|p| p.page.to_string_lossy().into_owned()).collect::<Vec<_>>().join("\n")))
}

fn page_save(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let path = s.resolve(req(p, "path")?)?;
    let body = req(p, "body")?;
    // A name given notes who saved the change, in the same write (issue #292).
    let author = p.get("author").map(String::as_str).filter(|a| !a.trim().is_empty());
    let expected = p.get("expected_body").map(String::as_str);
    let columns = p.get("columns").map(|line| notecraft_model::tablecols::parse(line));
    let justified = p.get("justify").map(|line| notecraft_model::justify::parse(line));
    let timestamp = page::save_body_with_layout(&path, body, expected, author, columns.as_ref(), justified.as_ref())?;
    Ok(Output::Text(timestamp))
}

fn page_versions(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    Ok(Output::Versions(page::versions(&s.resolve(req(p, "path")?)?)?))
}

fn page_version_restore(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let path = s.resolve(req(p, "path")?)?;
    page::restore_version(&path, req(p, "id")?)?;
    Ok(Output::None)
}

fn page_detach(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let path = s.resolve(req(p, "path")?)?;
    let name = req(p, "name")?;
    assets::remove(&path, name)?;
    Ok(Output::Text(format!("removed assets/{name}")))
}

fn page_attach(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let path = s.resolve(req(p, "path")?)?;
    Ok(Output::Text(assets::attach_file(&path, std::path::Path::new(req(p, "source")?))?))
}

/// Prepares one editor insertion and preserves the exact audio snapshot it describes.
fn page_transcript(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    use notecraft_formats::markdown::{Block, Span};

    let path = s.resolve(req(p, "path")?)?;
    let page = page::load_page(&path)?;
    if page.read_only {
        return Err(EngineError::BadParam("the page is read-only".into()));
    }
    let text = req(p, "text")?;
    if text.trim().is_empty() || text.len() > craft_voice_core::MAX_TRANSCRIPT_BYTES {
        return Err(EngineError::BadParam("enter a transcript of at most 64 KiB".into()));
    }
    let source = Path::new(req(p, "source")?);
    let name = source.file_name().and_then(|name| name.to_str()).ok_or_else(|| EngineError::BadParam("the audio needs a file name".into()))?;
    // Reuse the selected page attachment if it still contains the recognized bytes.
    let copy = path.join("assets").join(name);
    let existing = p.get("existing").is_some_and(|existing| existing == name)
        && std::fs::symlink_metadata(&copy).is_ok_and(|m| m.is_file())
        && same_recording(source, &copy);
    let link = if existing { format!("assets/{name}") } else { assets::attach_file(&path, source)? };
    let mut blocks = vec![Block::Paragraph(vec![Span { text: name.into(), link: Some(link), ..Span::default() }], Vec::new())];
    blocks.extend(
        text.lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(|line| Block::Paragraph(vec![Span { text: line.into(), ..Span::default() }], Vec::new())),
    );
    let snippet = match page.format {
        PageFormat::Html => notecraft_formats::render::blocks_to_html(&blocks),
        PageFormat::Cmgfm => notecraft_formats::render::blocks_to_markdown(&blocks),
    };
    Ok(Output::Text(snippet))
}

fn same_recording(source: &Path, attachment: &Path) -> bool {
    use std::io::{BufReader, Read};

    let (Ok(source), Ok(attachment)) = (std::fs::File::open(source), std::fs::File::open(attachment)) else { return false };
    let (mut source, mut attachment) = (BufReader::new(source), BufReader::new(attachment));
    let mut buffer = [0; 8192];
    let mut compared = [0; 8192];
    loop {
        let Ok(n) = source.read(&mut buffer) else { return false };
        if n == 0 {
            return attachment.read(&mut compared[..1]).is_ok_and(|extra| extra == 0);
        }
        if attachment.read_exact(&mut compared[..n]).is_err() || buffer[..n] != compared[..n] {
            return false;
        }
    }
}

fn default_format_get(s: &mut Session, _p: &Params) -> Result<Output, EngineError> {
    let (f, source) = s.settings.global_format();
    Ok(Output::Text(format!("{} ({})", f.id(), source.label())))
}

fn default_format_set(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    s.settings.set_default_format(PageFormat::parse(req(p, "format")?)?)?;
    Ok(Output::None)
}

fn date_time_formats_set(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let between = p.get("between").cloned().unwrap_or_default();
    let formats = notecraft_model::time::StampFormats { date: req(p, "date")?.into(), time: req(p, "time")?.into(), between };
    if !formats.is_valid() {
        return Err(EngineError::BadParam("Invalid date or time format".into()));
    }
    s.settings.set_date_time_formats(&formats)?;
    Ok(Output::None)
}

fn ribbon_layout_set(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let layout = RibbonLayout::parse(req(p, "layout")?).ok_or_else(|| EngineError::BadParam("layout must be classic or simplified".into()))?;
    s.settings.set(RIBBON_LAYOUT_KEY, layout.as_setting())?;
    Ok(Output::None)
}

fn draw_with_touch_set(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let on = match req(p, "on")?.trim() {
        "true" => "true",
        "false" => "false",
        _ => return Err(EngineError::BadParam("on must be true or false".into())),
    };
    s.settings.set(DRAW_WITH_TOUCH_KEY, on)?;
    Ok(Output::None)
}

/// Draw > Pencil Case: what is in the case, `pen=<nib>|eraser=<id>|command=<id>|shape=<id>` in
/// order.
pub const PENCIL_CASE_KEY: &str = "pencil_case";
/// Whether the pencil case is out: "true" or "false".
pub const PENCIL_CASE_SHOWN_KEY: &str = "pencil_case_shown";
/// Where the pencil case stands: `x,y,way,edge,open`, or empty until it is first put out.
pub const PENCIL_CASE_PLACE_KEY: &str = "pencil_case_place";
/// Whether choosing a tool folds the pencil case: "true" or "false".
pub const PENCIL_CASE_AUTO_FOLD_KEY: &str = "pencil_case_auto_fold";
/// No pencil case holds more than this. A case longer than the window scrolls.
pub const PENCIL_CASE_MOST_ITEMS: usize = 48;

fn true_or_false(value: &str, name: &str) -> Result<&'static str, EngineError> {
    match value.trim() {
        "true" => Ok("true"),
        "false" => Ok("false"),
        _ => Err(EngineError::BadParam(format!("{name} must be true or false"))),
    }
}

/// The case's items, checked: each a known kind, a pen a readable nib, a shape one the pen can
/// draw, an eraser or a command a plain name, none twice and no more than
/// [`PENCIL_CASE_MOST_ITEMS`].
fn pencil_case_items(text: &str) -> Result<String, EngineError> {
    let bad = |why: String| EngineError::BadParam(format!("items: {why}"));
    let mut items: Vec<String> = Vec::new();
    for item in text.split('|').map(str::trim).filter(|i| !i.is_empty()) {
        let (kind, value) = item.split_once('=').ok_or_else(|| bad(format!("{item} is not kind=value")))?;
        let plain = |v: &str| !v.is_empty() && v.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
        let item = match kind.trim() {
            "pen" => format!("pen={}", notecraft_ink::rack::Nib::parse(value).ok_or_else(|| bad(format!("{value} is not a pen")))?.write()),
            "shape" => format!("shape={}", notecraft_ink::shapes::Shape::parse(value).ok_or_else(|| bad(format!("{value} is not a shape")))?.id()),
            "eraser" | "command" if plain(value.trim()) => format!("{}={}", kind.trim(), value.trim()),
            _ => return Err(bad(format!("{item} is not a pen, shape, eraser or command"))),
        };
        if items.contains(&item) {
            return Err(bad(format!("{item} is in twice")));
        }
        items.push(item);
    }
    if items.len() > PENCIL_CASE_MOST_ITEMS {
        return Err(bad(format!("at most {PENCIL_CASE_MOST_ITEMS} things fit in the case")));
    }
    Ok(items.join("|"))
}

/// Where the case stands, checked: empty, or `x,y,way,edge,open`.
fn pencil_case_place(text: &str) -> Result<String, EngineError> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(String::new());
    }
    let fields: Vec<&str> = text.split(',').map(str::trim).collect();
    let ok = match fields.as_slice() {
        [x, y, way, edge, open] => {
            x.parse::<f32>().is_ok_and(f32::is_finite)
                && y.parse::<f32>().is_ok_and(f32::is_finite)
                && matches!(*way, "vertical" | "horizontal")
                && matches!(*edge, "left" | "right" | "top" | "bottom" | "none")
                && matches!(*open, "open" | "folded")
        }
        _ => false,
    };
    if !ok {
        return Err(EngineError::BadParam("place must be x,y,vertical|horizontal,left|right|top|bottom|none,open|folded".into()));
    }
    Ok(fields.join(","))
}

/// Draw > Pencil Case: keeps what is in the case, whether it is out, where it stands and whether
/// it folds after use. Only the parameters given change; all are checked before any is kept.
fn pencil_case_set(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let mut writes: Vec<(&str, String)> = Vec::new();
    if let Some(v) = p.get("items") {
        writes.push((PENCIL_CASE_KEY, pencil_case_items(v)?));
    }
    if let Some(v) = p.get("shown") {
        writes.push((PENCIL_CASE_SHOWN_KEY, true_or_false(v, "shown")?.into()));
    }
    if let Some(v) = p.get("place") {
        writes.push((PENCIL_CASE_PLACE_KEY, pencil_case_place(v)?));
    }
    if let Some(v) = p.get("auto_fold") {
        writes.push((PENCIL_CASE_AUTO_FOLD_KEY, true_or_false(v, "auto_fold")?.into()));
    }
    if writes.is_empty() {
        return Err(EngineError::BadParam("give at least one of items, shown, place or auto_fold".into()));
    }
    for (key, value) in writes {
        s.settings.set(key, &value)?;
    }
    Ok(Output::None)
}

/// The picture file names a page holds (png, jpg and jpeg), in name order.
fn picture_names(page: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = notecraft_store::assets::list(page)
        .into_iter()
        .map(|(name, _)| name)
        .filter(|name| {
            let lower = name.to_ascii_lowercase();
            [".png", ".jpg", ".jpeg"].iter().any(|ext| lower.ends_with(ext))
        })
        .collect();
    names.sort();
    names
}

/// Why [`ocr_refresh`] did not read one file of a page.
enum Unread {
    /// The models did not load, so no file can be read.
    Models(EngineError),
    /// This file could not be read, or its text not kept. The others still can be.
    File(String),
}

/// Reads the text and boxes of each picture in a page, when the picture changed (criteria A4 and
/// A5). The models come from the setting `ocr_models`: a folder with text-detection.onnx and
/// text-recognition.onnx. Nothing is downloaded. A file that cannot be read does not stop the
/// others: what was read is kept, and the error names each file that was not.
fn ocr_refresh(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let page = s.resolve(req(p, "path")?)?;
    let folder = models_setting(s).ok_or_else(|| {
        EngineError::BadParam("OCR is not set up: set ocr_models to the folder with text-detection.onnx and text-recognition.onnx".into())
    })?;
    // The models are loaded the first time something has to be read: a page whose pictures and
    // handwriting are as they were when last read reads nothing, and does not wait for them.
    let mut loaded: Option<std::sync::Arc<notecraft_ocr::OcrsReader>> = None;
    let mut reader = || -> Result<std::sync::Arc<notecraft_ocr::OcrsReader>, Unread> {
        if let Some(reader) = &loaded {
            return Ok(std::sync::Arc::clone(reader));
        }
        let reader = cached_ocr_reader(&folder).map_err(Unread::Models)?;
        loaded = Some(std::sync::Arc::clone(&reader));
        Ok(reader)
    };
    let (mut read, mut unchanged) = (0usize, 0usize);
    let mut failed: Vec<String> = Vec::new();
    let mut count = |name: &str, outcome: Result<bool, Unread>| {
        match outcome {
            Ok(true) => read += 1,
            Ok(false) => unchanged += 1,
            Err(Unread::File(why)) => failed.push(format!("{name}: {why}")),
            Err(Unread::Models(e)) => return Err(e),
        }
        Ok(())
    };
    for name in picture_names(&page) {
        count(&name, refresh_picture(&page.join("assets").join(&name), &mut reader))?;
    }
    // The page's handwriting (issue #549), for search to find.
    for name in notecraft_store::page::ink_files(&page) {
        count(&name, refresh_ink(&page, &name, &mut reader))?;
    }
    if failed.is_empty() {
        Ok(Output::Text(format!("{read} read, {unchanged} unchanged")))
    } else {
        Err(EngineError::BadParam(format!("{read} read, {unchanged} unchanged, {} failed: {}", failed.len(), failed.join("; "))))
    }
}

/// Reads a picture's text when the picture changed since it was last read. Returns whether it was.
fn refresh_picture(
    picture: &std::path::Path,
    reader: &mut impl FnMut() -> Result<std::sync::Arc<notecraft_ocr::OcrsReader>, Unread>,
) -> Result<bool, Unread> {
    let failed = |e: notecraft_ocr::OcrError| Unread::File(e.to_string());
    if notecraft_ocr::current_text(picture).map_err(failed)?.is_some() {
        return Ok(false);
    }
    let refreshed = notecraft_ocr::refresh_companion(reader()?.as_ref(), picture).map_err(failed)?;
    Ok(refreshed == notecraft_ocr::Refresh::Rewritten)
}

/// Where the text read from a page's ink file `name` is kept: `assets/<name>.ocr.json`, in the
/// format a picture's text is kept in, with its boxes in page points (issue #549).
pub fn ink_companion(page: &std::path::Path, name: &str) -> std::path::PathBuf {
    page.join("assets").join(format!("{name}.ocr.json"))
}

/// Reads the handwriting in a page's ink file `name` when the file changed since it was last read
/// (issue #549). The writing is drawn as a picture ([`crate::ink_picture`]) and read as a picture
/// is; its lines are kept at [`ink_companion`] with their boxes in page points, for search to find
/// and outline. A drawing with no writing in it, highlighter alone, is kept as read with no text,
/// and needs no models. The drawing itself is never changed. Returns whether it was read.
fn refresh_ink(
    page: &std::path::Path,
    name: &str,
    reader: &mut impl FnMut() -> Result<std::sync::Arc<notecraft_ocr::OcrsReader>, Unread>,
) -> Result<bool, Unread> {
    let failed = Unread::File;
    let bytes = std::fs::read(page.join(name)).map_err(|e| failed(e.to_string()))?;
    let hash = notecraft_ocr::fingerprint(&bytes);
    let companion = ink_companion(page, name);
    if notecraft_ocr::saved_at(&companion, &hash).is_some() {
        return Ok(false);
    }
    let (drawing, _) = notecraft_ink::svg::read(&String::from_utf8_lossy(&bytes)).map_err(|e| failed(format!("{e:?}")))?;
    let lines = match crate::ink_picture::draw(&drawing.strokes) {
        None => Vec::new(),
        Some(drawn) => {
            let (image, to_page) = drawn.into_parts();
            let pixels = image::DynamicImage::ImageLuma8(image).into_rgb8();
            reader()?
                .read_pixels(pixels)
                .map_err(|e| failed(e.to_string()))?
                .into_iter()
                .map(|line| {
                    let quad = line.quad.map(|p| {
                        let (x, y) = to_page(p.x, p.y);
                        notecraft_ocr::Point { x, y }
                    });
                    notecraft_ocr::Line::new(line.text, quad, line.confidence)
                })
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| failed(e.to_string()))?
        }
    };
    std::fs::create_dir_all(page.join("assets")).map_err(|e| failed(e.to_string()))?;
    notecraft_ocr::write_companion(&companion, name, &hash, &lines).map_err(|e| failed(e.to_string()))?;
    Ok(true)
}

/// Why the text of a picture could not be given (issue #274).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PictureTextError {
    /// The picture has not been read since it last changed, and no models are set up to read it.
    NotSetUp,
    /// The picture or the models could not be read, or the engine failed. The words say why.
    Failed(String),
}

impl std::fmt::Display for PictureTextError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PictureTextError::NotSetUp => {
                write!(f, "OCR is not set up: set ocr_models to the folder with text-detection.onnx and text-recognition.onnx")
            }
            PictureTextError::Failed(why) => write!(f, "{why}"),
        }
    }
}

/// The printed text of one picture, as Copy Text from Picture gives it (issue #274): the text read
/// the last time, when the picture has not changed since, or else the picture read now with the
/// models in `models` (the setting `ocr_models`). The picture is never changed; its companions are
/// written as when its page is opened. Takes no session, so the window can run it off its own thread.
pub fn picture_text(models: Option<&std::path::Path>, picture: &std::path::Path) -> Result<String, PictureTextError> {
    let failed = |e: notecraft_ocr::OcrError| PictureTextError::Failed(e.to_string());
    if let Some(text) = notecraft_ocr::current_text(picture).map_err(failed)? {
        return Ok(text.trim_end().to_string());
    }
    let models = models.ok_or(PictureTextError::NotSetUp)?;
    let reader = cached_ocr_reader(models).map_err(|e| PictureTextError::Failed(e.to_string()))?;
    notecraft_ocr::refresh_companion(reader.as_ref(), picture).map_err(failed)?;
    let text = notecraft_ocr::current_text(picture).map_err(failed)?.unwrap_or_default();
    Ok(text.trim_end().to_string())
}

/// The printed text of one picture in a page (issue #274), read now when it has not been read yet.
fn ocr_text(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let page = s.resolve(req(p, "path")?)?;
    let name = req(p, "picture")?;
    let Some(picture) = assets::picture_path(&page, name) else {
        return Err(EngineError::BadParam(format!("not a picture of the page: {name}")));
    };
    let models = models_setting(s);
    picture_text(models.as_deref(), &picture).map(Output::Text).map_err(|e| EngineError::BadParam(e.to_string()))
}

/// The OCR reader for a models folder, loaded the first time and kept while the setting names the same
/// folder. Loading the two models takes long enough to notice, and every page open used to pay it.
/// The folder of the OCR models: the setting `ocr_models`. The browser build has no folder of the
/// user's: its models are the ones the website serves, so the setting is not needed there.
pub fn models_setting(s: &Session) -> Option<std::path::PathBuf> {
    let set = s.settings.get("ocr_models").filter(|v| !v.trim().is_empty()).map(std::path::PathBuf::from);
    #[cfg(target_arch = "wasm32")]
    {
        return Some(set.unwrap_or_else(|| std::path::PathBuf::from("models/ocr")));
    }
    #[cfg(not(target_arch = "wasm32"))]
    set
}

fn cached_ocr_reader(models: &std::path::Path) -> Result<std::sync::Arc<notecraft_ocr::OcrsReader>, EngineError> {
    use std::sync::{Arc, Mutex, OnceLock};
    #[cfg(target_arch = "wasm32")]
    {
        // The browser reads its models once, from the site, and keeps them for every picture.
        static WEB: OnceLock<Arc<notecraft_ocr::OcrsReader>> = OnceLock::new();
        let _ = models;
        if let Some(reader) = WEB.get() {
            return Ok(Arc::clone(reader));
        }
        let reader =
            Arc::new(notecraft_ocr::OcrsReader::from_web_models().map_err(|e| EngineError::BadParam(format!("the OCR models did not load: {e:?}")))?);
        let _ = WEB.set(Arc::clone(&reader));
        return Ok(reader);
    }
    static CACHE: OnceLock<Mutex<Option<(std::path::PathBuf, Arc<notecraft_ocr::OcrsReader>)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(None));
    let mut slot = cache.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((folder, reader)) = slot.as_ref()
        && folder == models
    {
        return Ok(Arc::clone(reader));
    }
    let reader = Arc::new(
        notecraft_ocr::OcrsReader::from_model_files(&models.join("text-detection.onnx"), &models.join("text-recognition.onnx"))
            .map_err(|e| EngineError::BadParam(format!("the OCR models did not load: {e:?}")))?,
    );
    *slot = Some((models.to_path_buf(), Arc::clone(&reader)));
    Ok(reader)
}

/// Writes the alt text of a picture in a page. An empty text removes it.
fn alt_set(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let page = s.resolve(req(p, "path")?)?;
    let text = p.get("text").map(String::as_str).unwrap_or("");
    notecraft_store::assets::set_alt_text(&page, req(p, "picture")?, text)?;
    Ok(Output::None)
}

fn search_query(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let limit = match p.get("limit") {
        Some(l) => l.trim().parse::<usize>().map_err(|_| EngineError::BadParam("limit must be a number".into()))?.min(500),
        None => 40,
    };
    let query = req(p, "q")?;
    let hits = match p.get("scope").map(|scope| scope.trim()).filter(|scope| !scope.is_empty()) {
        Some(scope) => search::ranked_under(&s.resolve(scope)?, query, limit),
        None => search::ranked(s.root(), s.opened_elsewhere(), query, limit),
    };
    Ok(Output::Hits(hits))
}

/// Spoken words in approved transcripts (issue #550): the timed lines that hold the query, with
/// the recording and the time each was said, and the recordings in the scope with no timed
/// transcript to search. Refused while the audio search setting is off.
fn search_spoken(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    use notecraft_store::spoken;
    if s.settings.get(spoken::SETTING).as_deref().map(str::trim) != Some("true") {
        return Err(EngineError::BadParam(format!("searching spoken words is off; set {} to true to turn it on", spoken::SETTING)));
    }
    let limit = match p.get("limit") {
        Some(l) => l.trim().parse::<usize>().map_err(|_| EngineError::BadParam("limit must be a number".into()))?.min(500),
        None => 40,
    };
    let query = req(p, "q")?;
    let found = match p.get("scope").map(|scope| scope.trim()).filter(|scope| !scope.is_empty()) {
        Some(scope) => spoken::search([s.resolve(scope)?], query, limit),
        None => spoken::search(tree::child_dirs(s.root()).into_iter().chain(s.opened_elsewhere().iter().cloned()), query, limit),
    };
    Ok(Output::Spoken(found))
}

/// The tagged notes in a scope: what Find Tags lists in its Tags Summary (issue #166).
fn tags_find(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let limit = match p.get("limit") {
        Some(l) => l.trim().parse::<usize>().map_err(|_| EngineError::BadParam("limit must be a number".into()))?.min(tags::MAX),
        None => 500,
    };
    let only_page = match p.get("page").map(|v| v.trim()) {
        None | Some("" | "false") => false,
        Some("true") => true,
        Some(_) => return Err(EngineError::BadParam("page must be true or false".into())),
    };
    let unchecked = match p.get("unchecked").map(|v| v.trim()) {
        None | Some("" | "false") => false,
        Some("true") => true,
        Some(_) => return Err(EngineError::BadParam("unchecked must be true or false".into())),
    };
    let want = match p.get("tag").map(|t| t.trim()).filter(|t| !t.is_empty()) {
        Some(t) => Some(notecraft_model::Tag::parse(t).ok_or_else(|| EngineError::BadParam(format!("there is no tag called {t}")))?),
        None => None,
    };
    // Without a scope, every open notebook: the ones opened from another folder too.
    let scopes: Vec<PathBuf> = match p.get("scope").map(|x| x.trim()).filter(|x| !x.is_empty()) {
        Some(scope) => vec![s.resolve(scope)?],
        None => tree::child_dirs(s.root()).into_iter().chain(s.opened_elsewhere().iter().cloned()).collect(),
    };
    let mut found = tags::find(&scopes, only_page, tags::MAX);
    found.retain(|t| want.is_none_or(|w| t.tag == w) && (!unchecked || t.done == Some(false)));
    found.truncate(limit);
    Ok(Output::Tagged(found))
}

fn notebook_check(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let path = s.resolve(req(p, "path")?)?;
    Ok(Output::Report(check::check_tree(&path)))
}

/// Which way a whole page reads. Without `dir`, it reports; with it, it sets.
fn page_direction(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let path = s.resolve(req(p, "path")?)?;
    let Some(want) = p.get("dir").map(|d| d.trim().to_ascii_lowercase()) else {
        return Ok(Output::Text(page::direction(&path)?.map(Dir::id).unwrap_or("auto").to_string()));
    };
    let want = match want.as_str() {
        "rtl" => Some(Dir::Rtl),
        "ltr" => Some(Dir::Ltr),
        "auto" | "" | "none" => None,
        _ => return Err(EngineError::BadParam("dir must be rtl, ltr or auto".into())),
    };
    page::set_direction(&path, want)?;
    Ok(Output::Text(want.map(Dir::id).unwrap_or("auto").to_string()))
}

/// The boxes a page's blocks are arranged in. Without `boxes`, it reports them.
fn page_containers(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let path = s.resolve(req(p, "path")?)?;
    let Some(want) = p.get("boxes") else {
        return Ok(Output::Text(notecraft_model::container::write(&page::containers(&path)?)));
    };
    let boxes = notecraft_model::container::parse(want);
    if boxes.is_empty() && !want.trim().is_empty() {
        return Err(EngineError::BadParam("boxes is x,y,width,blocks per container, separated by semicolons".into()));
    }
    page::set_containers(&path, &boxes)?;
    Ok(Output::Text(notecraft_model::container::write(&boxes)))
}

/// A page's sheet (issue #269). Auto is no sheet: the page grows with its content.
fn page_paper_size(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let path = s.resolve(req(p, "path")?)?;
    if let Some(want) = p.get("size") {
        let want = want.trim();
        let paper = if want.is_empty() || want.eq_ignore_ascii_case("auto") {
            None
        } else {
            Some(notecraft_model::paper::Paper::parse(want).ok_or_else(|| EngineError::BadParam(format!("'{want}' is not a paper size")))?)
        };
        page::set_paper_size(&path, paper)?;
    }
    Ok(Output::Text(page::paper_size(&path)?.map_or_else(|| "auto".to_string(), notecraft_model::paper::Paper::write)))
}

/// One box's own paper and colour, over the page's (owner, 2026-12-28). Only what is given
/// changes; `none` clears it.
fn page_box_background(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let path = s.resolve(req(p, "path")?)?;
    let which = req(p, "box")?;
    let index: usize = which.trim().parse().map_err(|_| EngineError::BadParam(format!("'{which}' is not a box number")))?;
    let given = |key: &str| p.get(key).map(|v| v.trim()).filter(|v| !v.is_empty());
    let paper = match given("paper") {
        None => None,
        Some("none") => Some(None),
        Some(v) => Some(Some(notecraft_model::container::paper_id(v).ok_or_else(|| EngineError::BadParam(format!("'{v}' is not a paper")))?)),
    };
    let colour = match given("color") {
        None => None,
        Some("none") => Some(None),
        Some(v) => Some(Some(notecraft_model::container::parse_colour(v).ok_or_else(|| EngineError::BadParam(format!("'{v}' is not a colour")))?)),
    };
    if paper.is_none() && colour.is_none() {
        return Err(EngineError::BadParam("give paper, color or both".to_string()));
    }
    page::set_box_backdrop(&path, index, paper, colour)?;
    Ok(Output::Path(path))
}

fn page_paper(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let path = s.resolve(req(p, "path")?)?;
    let (paper, colour, rules) = (p.get("paper"), p.get("color"), p.get("rules"));
    // The colour of the lines, which a page given none draws in the theme's grey (issue #288).
    // Reported after the paper and the colour only when the page has one, so the answer a
    // page without it gives stays the two words it always was.
    let with_rules = |text: String, rules: Option<String>| match rules {
        Some(r) => format!("{text} {r}"),
        None => text,
    };
    if let Some(want) = rules {
        let want = want.trim();
        let want = (!want.is_empty() && want != "none").then_some(want);
        if let Some(c) = want
            && notecraft_model::NodeColor::parse(c).is_none()
        {
            return Err(EngineError::BadParam(format!("'{c}' is not one of the page colours")));
        }
        page::set_rule_colour(&path, want)?;
    }
    if paper.is_none() && colour.is_none() {
        let (have_paper, have_colour) = page::appearance(&path)?;
        let text = format!("{} {}", have_paper.unwrap_or_else(|| "none".into()), have_colour.unwrap_or_else(|| "none".into()));
        return Ok(Output::Text(with_rules(text, page::rule_colour(&path)?)));
    }
    let (was_paper, was_colour) = page::appearance(&path)?;
    let keep = |want: Option<&String>, was: Option<String>| match want.map(|w| w.trim()) {
        Some("") | Some("none") => None,
        Some(w) => Some(w.to_string()),
        None => was,
    };
    // An explicit `none` paper is written as `none` (issue #1106): a page that says it has no
    // lines keeps saying so after it is closed, instead of reading as never set.
    let paper = match paper.map(|w| w.trim()) {
        Some("") => None,
        Some(w) => Some(w.to_string()),
        None => was_paper,
    };
    let colour = keep(colour, was_colour);
    if let Some(c) = colour.as_deref()
        && notecraft_model::NodeColor::parse(c).is_none()
    {
        return Err(EngineError::BadParam(format!("'{c}' is not one of the page colours")));
    }
    page::set_appearance(&path, paper.as_deref(), colour.as_deref())?;
    let text = format!("{} {}", paper.unwrap_or_else(|| "none".into()), colour.unwrap_or_else(|| "none".into()));
    Ok(Output::Text(with_rules(text, page::rule_colour(&path)?)))
}

fn page_columns(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let path = s.resolve(req(p, "path")?)?;
    let Some(want) = p.get("widths") else {
        return Ok(Output::Text(notecraft_model::tablecols::write(&page::table_columns(&path)?)));
    };
    let widths = notecraft_model::tablecols::parse(want);
    if widths.is_empty() && !want.trim().is_empty() {
        return Err(EngineError::BadParam(
            "widths is block:w,w,w per table, separated by semicolons, with a ! for a table whose borders are hidden, and block@row.column=l|c|r~colour for aligned and shaded cells".into(),
        ));
    }
    page::set_table_columns(&path, &widths)?;
    Ok(Output::Text(notecraft_model::tablecols::write(&widths)))
}

fn page_read_only(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let path = s.resolve(req(p, "path")?)?;
    let Some(want) = p.get("locked") else {
        return Ok(Output::Text(page::read_only(&path)?.to_string()));
    };
    let locked = match want.trim() {
        "true" => true,
        "false" => false,
        _ => return Err(EngineError::BadParam("locked is true or false".into())),
    };
    page::set_read_only(&path, locked)?;
    Ok(Output::Text(locked.to_string()))
}

fn page_justify(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let path = s.resolve(req(p, "path")?)?;
    let Some(want) = p.get("blocks") else {
        return Ok(Output::Text(notecraft_model::justify::write(&page::justified(&path)?)));
    };
    let marked = notecraft_model::justify::parse(want);
    if marked.is_empty() && !want.trim().is_empty() {
        return Err(EngineError::BadParam(
            "blocks is the paragraphs' positions among the page's blocks, separated by commas, each with an optional :low, :medium or :high, or a spacing such as s3=6/12/18".into(),
        ));
    }
    page::set_justified(&path, &marked)?;
    Ok(Output::Text(notecraft_model::justify::write(&marked)))
}

/// Opens a notebook that lives outside the notebooks folder, keeping the open ones.
fn notebook_open(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let path = std::path::PathBuf::from(req(p, "path")?);
    Ok(Output::Path(s.open_notebook(&path)?))
}

fn open_page(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let page = s.page_to_show(req(p, "path")?)?;
    s.touched_shown(&page);
    Ok(Output::Path(page))
}

/// Puts a notebook away again. The folder and its notes are untouched.
fn notebook_close(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let path = std::path::PathBuf::from(req(p, "path")?);
    let closed = s.close_notebook(&path);
    s.touched_nothing();
    Ok(Output::Text(if closed { "closed".into() } else { "that notebook is not open".into() }))
}

fn tree_refresh(s: &mut Session, _p: &Params) -> Result<Output, EngineError> {
    s.touched_everything();
    // The session puts the number of nodes here once it has read them.
    Ok(Output::Count(0))
}

/// One line per node: the title indented by its depth, what it is, and the path
/// every other command takes.
fn tree_line(n: &tree::Node, root: &std::path::Path, depth: usize, out: &mut String) {
    let fmt = n.info.format.map(|f| format!(", {}", f.short())).unwrap_or_default();
    let path = n.path.strip_prefix(root).unwrap_or(&n.path).to_string_lossy().replace('\\', "/");
    out.push_str(&format!("{}{}  [{}{}]  {}\n", "  ".repeat(depth), n.info.title, n.info.kind.id(), fmt, path));
    for c in &n.children {
        tree_line(c, root, depth + 1, out);
    }
}

fn tree_read(s: &mut Session, p: &Params) -> Result<Output, EngineError> {
    let mut out = String::new();
    match p.get("path").map(String::as_str).filter(|t| !t.trim().is_empty()) {
        Some(path) => {
            let dir = s.resolve(path)?;
            let node = tree::load_tree(&dir).ok_or_else(|| StoreError::NotFound(path.to_string()))?;
            tree_line(&node, s.root(), 0, &mut out);
        }
        None => {
            for n in s.tree() {
                tree_line(n, s.root(), 0, &mut out);
            }
        }
    }
    Ok(Output::Text(out.trim_end().to_string()))
}

static REGISTRY: &[CommandSpec] = &[
    CommandSpec {
        id: "notebook.create",
        label: "New notebook",
        params: "name (required): the notebook's title\nformat (optional): html or cmgfm; default: the global setting\nempty (optional): true to leave the notebook empty instead of creating the first section and page\nfolder (optional): the full path of an existing folder to make the notebook in, such as a cloud folder from cloud.folders; the notebooks folder when left out. A notebook made elsewhere is opened from there",
        changes_tree: true,
        run: notebook_create,
    },
    CommandSpec {
        id: "cloud.folders",
        label: "List the cloud storage folders on this machine (OneDrive, Google Drive, Dropbox, kDrive, Nextcloud, ownCloud, pCloud, iCloud Drive)",
        params: "",
        changes_tree: false,
        run: cloud_folders,
    },
    CommandSpec {
        id: "node.create",
        label: "New section group, section or page",
        params: "parent (required): path of the notebook, group, section or page to add to\nkind (required): section-group, section or page\ntitle (required for section-group and section; optional for page, which is created untitled if left out)\nformat (optional): html or cmgfm. For a page, its format; for a group or section, the default for pages below",
        changes_tree: true,
        run: node_create,
    },
    CommandSpec {
        id: "node.demote",
        label: "Make a page a subpage of its preceding sibling",
        params: "path (required): the page to make a subpage",
        changes_tree: true,
        run: node_demote,
    },
    CommandSpec {
        id: "node.promote",
        label: "Promote a subpage to its parent's level",
        params: "path (required): the subpage to promote",
        changes_tree: true,
        run: node_promote,
    },
    CommandSpec {
        id: "node.move",
        label: "Move a page, section or section group into another notebook, section group, section or page",
        params: "path (required): the page, section or section group to move
to (required): where it goes; it is put last there",
        changes_tree: true,
        run: node_move,
    },
    CommandSpec {
        id: "node.place",
        label: "Put a page, section, section group or notebook just before another, or last, where a drag drops it",
        params: "path (required): the page, section, section group or notebook to place
to (required, but not for a notebook): where it goes: a section, section group, notebook or page for a page, a notebook or section group for a section or group
before (optional): the node in `to` (for a notebook, the open notebook) it goes just before; left out, it goes last",
        changes_tree: true,
        run: node_place,
    },
    CommandSpec {
        id: "node.copy",
        label: "Copy a page, section or section group into another notebook, section group, section or page",
        params: "path (required): the page, section or section group to copy
to (required): where the copy goes; it is put last there, and every node in it gets a new id",
        changes_tree: true,
        run: node_copy,
    },
    CommandSpec {
        id: "export.prepare", label: "Review portable export",
        params: "path (required): page, section, group or notebook\nsnapshot_path (optional): open page inside this scope\nbody (optional): unsaved body paired with snapshot_path, in its original format\nink (optional): changed live ink.svg paired with the editor snapshot",
        changes_tree: false, run: export_prepare,
    },
    CommandSpec {
        id: "export.write", label: "Write reviewed export",
        params: "folder (required): existing destination outside the source notebook; creates a new export folder without overwriting",
        changes_tree: false, run: export_write,
    },
    CommandSpec {
        id: "export.cancel", label: "Cancel export", params: "", changes_tree: false, run: export_cancel,
    },
    CommandSpec {
        id: "page.templates",
        label: "List the page templates, built in and saved: one line each, with the id, the category and the name, separated by tabs",
        params: "",
        changes_tree: false,
        run: page_templates_list,
    },
    CommandSpec {
        id: "section.set_template",
        label: "Set the template new pages in a section start from",
        params: "path (required): the section
template: the template's id, as page.templates lists it; left out, new pages start blank",
        changes_tree: false,
        run: section_set_template,
    },
    CommandSpec {
        id: "section.merge",
        label: "Merge a section into another: its pages go after the other's, and the emptied section goes, a copy of it in the recycle bin",
        params: "path (required): the section whose pages move
into (required): the section they go into
Returns JSON: `into`, and `moved`, each page as [its folder name before, its folder name now]",
        changes_tree: true,
        run: section_merge,
    },
    CommandSpec {
        id: "page.from_template",
        label: "A new page started from a template",
        params: "parent (required): the section (or page, for a subpage) the new page goes in, last
template (required): the template's id, as page.templates lists it (builtin:meeting-notes, saved:lab-report)
year, month (optional, calendars): the month the calendar is for; default: this month
week_start (optional, calendars): the day weeks start on, 0 (Sunday) to 6 (Saturday); default 0
style (optional, calendars): classic, meadow, sunset, berry or plain; default classic
layout (optional, calendars): stacked, or side for boxes side by side; default: the template's own
first_month (optional, yearly calendars): the month the year starts in, 1 to 12; default: the template's own (7 for builtin:fiscal-year)
size (optional, calendars): small, medium or large, how wide the days are drawn; default medium",
        changes_tree: true,
        run: page_from_template,
    },
    CommandSpec {
        id: "page.insert_calendar",
        label: "Put a month or a year calendar into a page that is already there",
        params: "path (required): the page
kind (required): month, for one month under its heading, or year, for its title and twelve months
after (optional): the block the calendar goes after, counted from 0; default: the end of the page
year, month (optional): the month, or the year a year calendar starts in; default: this month
week_start (optional): the day weeks start on, 0 (Sunday) to 6 (Saturday); default 0
style (optional): classic, meadow, sunset, berry or plain; default classic
first_month (optional, year): the month the year starts in, 1 to 12; default 1
size (optional): small, medium or large, how wide the days are drawn; default medium",
        changes_tree: false,
        run: page_insert_calendar,
    },
    CommandSpec {
        id: "page.insert_object",
        label: "Put an object into a page that is already there: code, a diagram, a chart or an equation",
        params: "path (required): the page
kind (required): code, flowchart, sequence, state, class, entity, gantt, mindmap, pie, sankey or equation
after (optional): the block the object goes after, counted from 0; default: the end of the page",
        changes_tree: false,
        run: page_insert_object,
    },
    CommandSpec {
        id: "page.save_template",
        label: "Keep a page as a template",
        params: "path (required): the page; its words, boxes, ink, files, paper and colour are kept, not its subpages
name (required): the template's name",
        changes_tree: false,
        run: page_save_template,
    },
    CommandSpec {
        id: "page.remove_template",
        label: "Take away a page saved as a template",
        params: "template (required): the saved template's id (saved:...). Built-in templates cannot be removed",
        changes_tree: false,
        run: page_remove_template,
    },
    CommandSpec {
        id: "node.move_up",
        label: "Move a page up among its siblings",
        params: "path (required): the page to move up",
        changes_tree: true,
        run: node_move_up,
    },
    CommandSpec {
        id: "node.renumber",
        label: "Renumber the pages of a section or page ten apart, keeping their order",
        params: "path (required): the section or page whose child pages are renumbered",
        changes_tree: true,
        run: node_renumber,
    },
    CommandSpec {
        id: "node.move_down",
        label: "Move a page down among its siblings",
        params: "path (required): the page to move down",
        changes_tree: true,
        run: node_move_down,
    },
    CommandSpec {
        id: "node.color",
        label: "Colour a notebook, section group or section",
        params: "path (required): the notebook, group or section\ncolor (required): purple, blue, teal, green, yellow, orange, red, magenta, gray, or none for the theme's own colour",
        changes_tree: true,
        run: node_color,
    },
    CommandSpec {
        id: "node.delete",
        label: "Recycle a page, section or group, or permanently delete inside a protected section",
        params: "path (required): the page, section or group to delete\ndisposition (optional): require recycle or permanent, refusing a different outcome",
        changes_tree: true,
        run: node_delete,
    },
    CommandSpec {
        id: "recycle.list",
        label: "List recycled items in a notebook",
        params: "notebook (required): the notebook whose recycle bin to list",
        changes_tree: false,
        run: recycle_list,
    },
    CommandSpec {
        id: "recycle.restore",
        label: "Restore an item from a notebook's recycle bin",
        params: "notebook (required)\nid (required): an id returned by recycle.list",
        changes_tree: true,
        run: recycle_restore,
    },
    CommandSpec {
        id: "recycle.purge",
        label: "Permanently delete an item from a notebook's recycle bin",
        params: "notebook (required)\nid (required): an id returned by recycle.list",
        changes_tree: true,
        run: recycle_purge,
    },
    CommandSpec {
        id: "backup.now",
        label: "Back up notebooks now into the backup folder, keeping the newest few of each",
        params: "folder (optional): where backups go; the one chosen in the settings when left out\nnotebook (optional): one notebook; every open notebook when left out\nkeep (optional): how many backups of each notebook to keep",
        changes_tree: false,
        run: backup_now,
    },
    CommandSpec {
        id: "backup.list",
        label: "List notebook backups, newest first",
        params: "folder (optional): the backup folder; the one chosen in the settings when left out\nnotebook (optional): only this notebook's backups",
        changes_tree: false,
        run: backup_list,
    },
    CommandSpec {
        id: "backup.restore",
        label: "Copy a page, section or group out of a backup into its notebook, or a whole backup in as a new notebook, never overwriting",
        params: "backup (required): a backup folder returned by backup.list\nnode (optional): a page, section or group in the backup, absolute or relative to its notebook; the whole backup when left out",
        changes_tree: true,
        run: backup_restore,
    },
    CommandSpec {
        id: "node.title",
        label: "Rename the title of a node",
        params: "path (required)\ntitle (required)",
        changes_tree: true,
        run: node_title,
    },
    CommandSpec { id: "window.new", label: "Open another note window", params: "path (optional): the current page; omitted for an empty window", changes_tree: false, run: window_new },
    CommandSpec { id: "window.quick-note", label: "Create a persistent Quick Note", params: "", changes_tree: true, run: window_quick_note },
    CommandSpec { id: "page.load", label: "Open a page", params: "path (required): the page", changes_tree: false, run: page_load },
    CommandSpec {
        id: "task.create",
        label: "Make a follow-up task from a page: a calendar task file (.ics) with a due day and a link back to the page",
        params: "path (required): the page the task comes from\ntitle (required): what is to be done\nfolder (required): where the task file goes\ndue (optional): the day it is due, as 2026-12-04; no date without it\nnotes (optional): more about it\nlink (optional): false to leave out the link to the page",
        changes_tree: false,
        run: task_create,
    },
    CommandSpec {
        id: "calendar.events",
        label: "The meetings in a calendar file on one day",
        params: "file (required): an iCalendar (.ics) file, which is only read\nday (optional): the day, as 2026-11-23; today without it",
        changes_tree: false,
        run: calendar_events,
    },
    CommandSpec {
        id: "authors.list",
        label: "Who changed the pages of the open notebooks",
        params: "",
        changes_tree: false,
        run: authors_list,
    },
    CommandSpec {
        id: "authors.find",
        label: "The pages one person changed",
        params: "author (optional): a name from authors.list; left out, the pages whose author is unknown",
        changes_tree: false,
        run: authors_find,
    },
    CommandSpec {
        id: "page.save",
        label: "Save a page",
        params: "path (required): the page\nbody (required): the editable part (inside of the HTML body, or the Markdown after the front matter)\nexpected_body (optional): refuse a save if the editable part changed since loading\nauthor (optional): the name of who made the change, noted in the page beside the others who changed it\ncolumns (optional): updated block-indexed table widths and cell layout\njustify (optional): updated block-indexed paragraph alignment and spacing",
        changes_tree: false,
        run: page_save,
    },
    CommandSpec {
        id: "page.versions",
        label: "List saved page versions",
        params: "path (required): the page",
        changes_tree: false,
        run: page_versions,
    },
    CommandSpec {
        id: "page.version.restore",
        label: "Restore a saved page version",
        params: "path (required): the page\nid (required): the saved version id from page.versions",
        changes_tree: false,
        run: page_version_restore,
    },
    CommandSpec {
        id: "page.direction",
        label: "Which way a page reads",
        params: "path (required): the page
dir (optional): rtl, ltr, or auto to let every line decide; without it the current setting is reported",
        changes_tree: false,
        run: page_direction,
    },
    CommandSpec {
        id: "page.containers",
        label: "How a page's blocks are arranged in boxes",
        params: "path (required): the page
boxes (optional): x,y,width,blocks per container, separated by semicolons. The counts must add up to the page's blocks. They are written into the page's text as elements around the blocks; empty puts the page back in one column. Without it, the current arrangement is reported",
        changes_tree: false,
        run: page_containers,
    },
    CommandSpec {
        id: "page.box_background",
        label: "One box's own paper and colour, drawn behind its words over the page's",
        params: "path (required): the page
box (required): the box, counted from 0 in reading order
paper (optional): narrow, college, standard, wide, grid-small, grid-medium, grid-large, grid-huge, dots-small, dots-medium, dots-large, dots-triangle, lines, grid, or none to show the page's paper
color (optional): purple, blue, teal, green, yellow, orange, red, magenta, gray, #RRGGBB, or none to show the page's colour. At least one of paper and color is given",
        changes_tree: false,
        run: page_box_background,
    },
    CommandSpec {
        id: "page.paper",
        label: "The paper a page is drawn on, the colour behind it and the colour of its lines",
        params: "path (required): the page
paper (optional): none, narrow, college, standard, wide, grid-small, grid-medium, grid-large, grid-huge, dots-small, dots-medium, dots-large, dots-triangle, craft-lines, craft-grid
color (optional): purple, blue, teal, green, yellow, orange, red, magenta, gray, or none
rules (optional): the colour of the rule and grid lines, one of the same colours, or none for the theme's own grey. Without paper or color, the page's own are reported, followed by the lines' colour when it has one",
        changes_tree: false,
        run: page_paper,
    },
    CommandSpec {
        id: "page.paper_size",
        label: "The sheet a page is written for: its size, which way it is turned and its margins",
        params: "path (required): the page
size (optional): auto, or a size (letter, legal, tabloid, executive, a3, a4, a5, a6, b4, b5, index3x5, index4x6, index5x8, or custom:WIDTHxHEIGHT in millimetres) followed by portrait or landscape and the margins in millimetres as top,right,bottom,left, as in a4 portrait 20,20,20,20. Without it, the page's own is reported, or auto",
        changes_tree: false,
        run: page_paper_size,
    },
    CommandSpec {
        id: "page.columns",
        label: "How wide the columns of a page's tables are, which tables have their borders hidden, how their cells are aligned and shaded, and which are merged",
        params: "path (required): the page
widths (optional): block:w,w,w per table, separated by semicolons, with a ! after the widths (or on its own, as in 3:!) for a table whose borders are hidden, and block@row.column=a,row.column=a for cells aligned l(eft), c(enter) or r(ight) and shaded with ~ and a colour (purple, blue, teal, green, yellow, orange, red, magenta or gray), as in 2@1.0=c~yellow, and block+row.column=RxC for a merged cell R rows by C columns from that cell, as in 2+1.0=1x2, with the heading as row 0; empty puts every table back to the usual width, borders, alignment, shading and cells. Without it, the current layout is reported",
        changes_tree: false,
        run: page_columns,
    },
    CommandSpec {
        id: "page.read_only",
        label: "Lock a page read only, or unlock it",
        params: "path (required): the page
locked (optional): true to lock the page read only, false to unlock it. Without it, the current state is reported as true or false",
        changes_tree: false,
        run: page_read_only,
    },
    CommandSpec {
        id: "page.justify",
        label: "Which paragraphs of a page are stretched to fill the column",
        params: "path (required): the page
blocks (optional): the justified paragraphs' positions among the page's blocks, separated by commas, each with an optional strength after a colon (low, medium or high; a number on its own is medium), as in '4, 11:high'; a paragraph can instead be aligned (2:center) or given extra room in points, sN=before/after/line, as in 's3=6/12/18' (space before, space after and the least height of a line; at most 200 each); empty draws every paragraph ragged and with no extra room. Without it, the page's own are reported",
        changes_tree: false,
        run: page_justify,
    },
    CommandSpec {
        id: "page.transcript",
        label: "Prepare a reviewed transcript and preserve its source audio",
        params: "path (required): destination page\nsource (required): snapshot of the original recording\ntext (required): reviewed text, at most 64 KiB\nexisting (optional): reuse this page attachment if its bytes still match",
        changes_tree: false,
        run: page_transcript,
    },
    CommandSpec {
        id: "page.attach",
        label: "Attach a file to a page",
        params: "path (required): the page\nsource (required): a file to copy into the page's assets folder",
        changes_tree: false,
        run: page_attach,
    },
    CommandSpec {
        id: "page.detach",
        label: "Take a file out of a page's folder",
        params: "path (required): the page\nname (required): the file in the page's assets folder, as page.load reports it. The file is deleted; a line that linked to it is left alone",
        changes_tree: false,
        run: page_detach,
    },
    CommandSpec {
        id: "settings.default_format.get",
        label: "Show the global default format",
        params: "",
        changes_tree: false,
        run: default_format_get,
    },
    CommandSpec {
        id: "settings.default_format.set",
        label: "Set the global default format",
        params: "format (required): html or cmgfm",
        changes_tree: false,
        run: default_format_set,
    },
    CommandSpec {
        id: "settings.date_time_formats.set",
        label: "Set how NoteCraft displays and inserts dates and times",
        params: "date, time (both required): date codes %Y %y %m %d %e %A %a %B %b; time codes %H %I %M %p; %- before a number's code (%-d, %-H) drops its leading zero; %% for a percent sign. An empty string restores the default for that field. between (optional): what goes between the date and the time, `, ` when empty",
        changes_tree: false,
        run: date_time_formats_set,
    },
    CommandSpec {
        id: "ribbon.layout",
        label: "Set the ribbon layout",
        params: "layout (required): classic or simplified",
        changes_tree: false,
        run: ribbon_layout_set,
    },
    CommandSpec {
        id: "ink.draw_with_touch",
        label: "Choose whether a finger draws",
        params: "on (required): true, a finger draws with the tool in hand; false, a finger moves the page and only a pen draws",
        changes_tree: false,
        run: draw_with_touch_set,
    },
    CommandSpec {
        id: "ink.pencil_case",
        label: "Keep the pencil case: what is in it, whether it is out, where it stands",
        params: "items (optional): the case's contents in order, at most 48, pen=<kind:#rrggbb:tenths[:dashed|dotted]>|shape=<id>|eraser=<id>|command=<id>; empty for none\nshown (optional): true to put the case out, false to put it away\nplace (optional): x,y,vertical|horizontal,left|right|top|bottom|none,open|folded; empty to place it afresh\nauto_fold (optional): true to fold the case after a tool is chosen in it",
        changes_tree: false,
        run: pencil_case_set,
    },
    CommandSpec {
        id: "ocr.refresh",
        label: "Read the text and boxes of the pictures and handwriting in a page",
        params: "path (required): the page, relative to the notebooks folder
Needs the setting ocr_models: a folder with text-detection.onnx and text-recognition.onnx. A picture is read again only when its bytes changed. The page's ink is read the same way, for search; what is read is kept in assets/<ink file>.ocr.json with its boxes in page points. A picture or drawing that cannot be read does not stop the others: the rest are read and kept, and the error names each one that failed",
        changes_tree: false,
        run: ocr_refresh,
    },
    CommandSpec {
        id: "ocr.text",
        label: "Give the printed text of a picture in a page",
        params: "path (required): the page, relative to the notebooks folder
picture (required): the picture's file name in the page's assets folder
The text read when the page was opened is given while the picture is unchanged; otherwise the picture is read now, which needs the setting ocr_models",
        changes_tree: false,
        run: ocr_text,
    },
    CommandSpec {
        id: "alt.set",
        label: "Write the alt text of a picture in a page",
        params: "path (required): the page, relative to the notebooks folder
picture (required): the picture's file name in the page's assets
text (optional): the alt text; empty removes it",
        changes_tree: false,
        run: alt_set,
    },
    CommandSpec {
        id: "search.query",
        label: "Search all pages",
        params: "q (required): text to find\nlimit (optional): at most this many hits (default 40, at most 500)\nscope (optional): page or folder to search, relative to the notebooks folder; every open notebook when left out",
        changes_tree: false,
        run: search_query,
    },
    CommandSpec {
        id: "search.spoken",
        label: "Search spoken words in recordings",
        params: "q (required): words said in a recording\nlimit (optional): at most this many lines (default 40, at most 500)\nscope (optional): page or folder to search, relative to the notebooks folder; every open notebook when left out\nThe words searched are the timed lines of transcripts approved with Insert > Transcribe. Off until the setting audio_search is true",
        changes_tree: false,
        run: search_spoken,
    },
    CommandSpec {
        id: "tags.find",
        label: "Find tagged notes",
        params: "scope (optional): a page, section, section group or notebook to look in, relative to the notebooks folder; every open notebook when left out\npage (optional): true to look in the scope page alone, without its subpages\ntag (optional): only this tag, by its id (todo, important, question and the rest)\nunchecked (optional): true for only the To Do items not yet ticked\nlimit (optional): at most this many lines (default 500, at most 2000)",
        changes_tree: false,
        run: tags_find,
    },
    CommandSpec {
        id: "notebook.open",
        label: "Open a notebook or initialize an empty folder",
        params: "path (required): a notebook folder anywhere on this machine, or an empty folder to initialize as a notebook named after the folder. The notebooks already open stay open, and this one is opened again next time",
        changes_tree: true,
        run: notebook_open,
    },
    CommandSpec {
        id: "open.page",
        label: "Find the page to show for a notebook, section group, section or page",
        params: "path (required): relative to the notebooks folder, or a full path. A page is itself; anything else gives its first page. A notebook kept somewhere else is opened first, and one that was put away is opened again",
        changes_tree: true,
        run: open_page,
    },
    CommandSpec {
        id: "notebook.close",
        label: "Put away a notebook without deleting it",
        params: "path (required): the notebook's folder. Nothing is deleted",
        changes_tree: true,
        run: notebook_close,
    },
    CommandSpec {
        id: "notebook.check",
        label: "Check a notebook against the folder rules",
        params: "path (required): the notebook",
        changes_tree: false,
        run: notebook_check,
    },
    CommandSpec {
        id: "tree.read",
        label: "List the notebooks, sections and pages",
        params: "path (optional): start at this node instead of listing every notebook",
        changes_tree: false,
        run: tree_read,
    },
    CommandSpec { id: "tree.refresh", label: "Reload the tree from disk", params: "", changes_tree: false, run: tree_refresh },
    CommandSpec { id: "voice.start", label: "Start local reviewed dictation", params: "target (required): opaque insertion ticket", changes_tree: false, run: crate::voice::start },
    CommandSpec { id: "voice.stop", label: "Stop capture and finalize dictation", params: "session (required): voice session id", changes_tree: false, run: crate::voice::stop },
    CommandSpec { id: "voice.cancel", label: "Discard the voice session", params: "session (required): voice session id", changes_tree: false, run: crate::voice::cancel },
    CommandSpec { id: "voice.status", label: "Read voice lifecycle status without transcript content", params: "", changes_tree: false, run: crate::voice::status },
    CommandSpec { id: "voice.draft.set", label: "Review and edit the local transcript", params: "session (required): voice session id\nrevision (required): expected transcript revision\ntext (required): reviewed transcript, at most 64 KiB", changes_tree: false, run: crate::voice::draft },
    CommandSpec { id: "voice.retarget", label: "Choose a new insertion position", params: "session (required): voice session id\ntarget (required): opaque insertion ticket", changes_tree: false, run: crate::voice::retarget },
    CommandSpec { id: "voice.commit", label: "Insert the reviewed local transcript", params: "session (required): voice session id\nrevision (required): approved transcript revision", changes_tree: false, run: crate::voice::commit },
];

pub fn registry() -> &'static [CommandSpec] {
    REGISTRY
}

/// The text of `docs/commands.md`, generated from the registry. A test keeps the file in step.
#[cfg(test)]
fn commands_markdown() -> String {
    let mut out = String::from(
        "# Commands\n\nGenerated from the command registry. Do not edit by hand: run\n`UPDATE_DOCS=1 cargo test -p notecraft-engine commands_doc` to refresh it.\n\
         Every front end (window, `notecraft-cli run`, the control channel) uses these ids.\n\n",
    );
    for c in REGISTRY {
        out.push_str(&format!("## `{}`\n\n{}{}.\n\n", c.id, c.label, if c.changes_tree { " (changes the tree)" } else { "" }));
        if c.params.is_empty() {
            out.push_str("No parameters.\n\n");
        } else {
            out.push_str("Parameters:\n\n");
            for line in c.params.lines() {
                out.push_str(&format!("- {line}\n"));
            }
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_store::Settings;
    use notecraft_store::testing::TempDir;

    /// A reviewed export is independent of later source edits and cancellation writes nothing.
    #[test]
    fn portable_export_reviews_snapshots_and_cancels_without_writing() {
        let t = TempDir::new("portable-command");
        let mut s = session(&t);
        let nb = path_of(s.run("notebook.create", &p(&[("name", "Travel")])).expect("notebook"));
        let page = nb.join("new-section-1/untitled-page");
        let file = page.join("index.html");
        let before = std::fs::read(&file).expect("source");
        let path = page.to_string_lossy().to_string();
        let out = t.path().join("out");
        std::fs::create_dir(&out).expect("destination");
        let dest = out.to_string_lossy().to_string();
        let ink = "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:nc=\"https://notecraft.org/ns/ink\"><path d=\"M0 0 L2 2\"/></svg>";
        s.run(
            "export.prepare",
            &p(&[("path", &path), ("snapshot_path", &path), ("body", "<p><strong>Unsaved</strong></p><img src=\"ink.svg\">"), ("ink", ink)]),
        )
        .expect("prepare");
        assert_eq!(std::fs::read_dir(&out).expect("out").count(), 0);
        assert_eq!(std::fs::read(&file).expect("source"), before);
        page::save_body(&page, "<p>Later edit</p>").expect("later");
        let exported = path_of(s.run_with_origin("export.write", &p(&[("folder", &dest)]), crate::InvocationOrigin::LocalUi).expect("write"));
        assert_eq!(std::fs::read_to_string(exported.join("new-section-1/untitled-page/ink.svg")).expect("unsaved ink"), ink);
        assert!(!page.join("ink.svg").exists(), "the live drawing was not saved to the source");
        assert!(page::load_page(&exported.join(page.strip_prefix(&nb).expect("relative"))).expect("reopen").body.contains("Unsaved"));
        assert!(page::load_page(&page).expect("source").body.contains("Later edit"));
        let again = path_of(s.run_with_origin("export.write", &p(&[("folder", &dest)]), crate::InvocationOrigin::LocalUi).expect("collision safe"));
        assert_ne!(exported, again);
        s.run("export.cancel", &Params::new()).expect("cancel");
        assert!(s.run_with_origin("export.write", &p(&[("folder", &dest)]), crate::InvocationOrigin::LocalUi).is_err());
        assert!(s.run("export.prepare", &p(&[("path", &path), ("snapshot_path", "../outside"), ("body", "bad")])).is_err());
        assert!(s.run_with_origin("export.write", &p(&[("folder", &dest)]), crate::InvocationOrigin::LocalUi).is_err());
    }

    /// node.place puts a page where a drag drops it: before another page, or last, or into
    /// another section, and says where it went.
    #[test]
    fn a_page_is_placed_before_another_or_last() {
        let t = TempDir::new("place-command");
        let mut s = session(&t);
        let nb = path_of(s.run("notebook.create", &p(&[("name", "Course")])).expect("notebook"));
        let section = nb.join("new-section-1");
        let first = section.join("untitled-page");
        let second =
            path_of(s.run("node.create", &p(&[("parent", &section.to_string_lossy()), ("kind", "page"), ("title", "Second")])).expect("page"));
        let titles = |s: &Session| s.tree()[0].children[0].children.iter().map(|n| n.info.title.clone()).collect::<Vec<_>>();
        assert_eq!(titles(&s).last().map(String::as_str), Some("Second"));
        let placed = path_of(
            s.run("node.place", &p(&[("path", &second.to_string_lossy()), ("to", &section.to_string_lossy()), ("before", &first.to_string_lossy())]))
                .expect("place"),
        );
        assert_eq!(titles(&s).first().map(String::as_str), Some("Second"), "first now: {:?}", titles(&s));
        assert_eq!(placed, std::fs::canonicalize(&second).expect("same folder"));
        s.run("node.place", &p(&[("path", &second.to_string_lossy()), ("to", &section.to_string_lossy()), ("before", "")])).expect("last");
        assert_eq!(titles(&s).last().map(String::as_str), Some("Second"));
        assert!(
            s.run("node.place", &p(&[("path", &section.to_string_lossy()), ("to", &first.to_string_lossy())])).is_err(),
            "a page holds no section"
        );
    }

    /// Notebooks are put in the order they were dragged into, wherever each is kept, and the
    /// order holds when the window opens again.
    #[test]
    fn notebooks_keep_the_order_they_were_dragged_into() {
        let t = TempDir::new("place-notebooks");
        let mut s = session(&t);
        let first = path_of(s.run("notebook.create", &p(&[("name", "Alpha")])).expect("notebook"));
        let second = path_of(s.run("notebook.create", &p(&[("name", "Beta")])).expect("notebook"));
        // One kept somewhere else, opened beside them.
        let away = t.path().join("away");
        std::fs::create_dir_all(&away).expect("dir");
        let mut other = Session::new(&away, Settings::at(t.path().join("other.toml"))).expect("other");
        let third = path_of(other.run("notebook.create", &p(&[("name", "Gamma")])).expect("notebook"));
        s.run_with_origin("notebook.open", &p(&[("path", &third.to_string_lossy())]), crate::InvocationOrigin::LocalUi).expect("open");
        let titles = |s: &Session| s.tree().iter().map(|n| n.info.title.clone()).collect::<Vec<_>>();
        assert_eq!(titles(&s), ["Alpha", "Beta", "Gamma"]);
        s.run("node.place", &p(&[("path", &third.to_string_lossy()), ("before", &first.to_string_lossy())])).expect("place");
        assert_eq!(titles(&s), ["Gamma", "Alpha", "Beta"], "the one from elsewhere goes first");
        s.run("node.place", &p(&[("path", &first.to_string_lossy())])).expect("last");
        assert_eq!(titles(&s), ["Gamma", "Beta", "Alpha"]);
        let _ = second;
        let again = Session::new(&t.path().join("notebooks"), s.settings.clone()).expect("again");
        assert_eq!(titles(&again), ["Gamma", "Beta", "Alpha"], "and it is remembered");
    }

    #[test]
    fn backup_commands_back_up_list_and_restore_without_overwriting() {
        let t = TempDir::new("backup-commands");
        let mut s = session(&t);
        let folder = t.path().join("backups");
        let folder_text = folder.to_string_lossy().into_owned();
        assert!(s.run_with_origin("backup.now", &p(&[]), crate::InvocationOrigin::LocalUi).is_err(), "no folder chosen and none given");
        let nb = path_of(s.run("notebook.create", &p(&[("name", "Work")])).expect("notebook"));
        let made = match s.run_with_origin("backup.now", &p(&[("folder", &folder_text)]), crate::InvocationOrigin::LocalUi).expect("back up") {
            Output::Backups(made) => made,
            other => panic!("expected backups, got {other:?}"),
        };
        assert_eq!(made.len(), 1);
        assert_eq!(made[0].title, "Work");
        backup::Config { folder: Some(folder.clone()), automatic: false, every_hours: 24, keep: 1 }.save(&s.settings).expect("config");
        s.run_with_origin("backup.now", &p(&[]), crate::InvocationOrigin::LocalUi).expect("back up into the chosen folder");
        let listed = match s.run_with_origin("backup.list", &p(&[]), crate::InvocationOrigin::LocalUi).expect("list") {
            Output::Backups(list) => list,
            other => panic!("expected backups, got {other:?}"),
        };
        assert_eq!(listed.len(), 1, "keep = 1 pruned the older one");
        let snap = listed[0].path.to_string_lossy().into_owned();
        let section = tree::child_dirs(&nb).into_iter().next().expect("first section");
        let name = section.file_name().expect("name").to_string_lossy().into_owned();
        let copy = path_of(
            s.run_with_origin("backup.restore", &p(&[("backup", &snap), ("node", &name)]), crate::InvocationOrigin::LocalUi)
                .expect("restore section"),
        );
        assert!(copy.starts_with(std::fs::canonicalize(&nb).expect("nb")));
        assert!(section.is_dir(), "the section that is there is not touched");
        let restored =
            path_of(s.run_with_origin("backup.restore", &p(&[("backup", &snap)]), crate::InvocationOrigin::LocalUi).expect("restore notebook"));
        assert_eq!(tree::load_notebooks(s.root()).len(), 2, "the whole backup comes back beside the notebook");
        assert!(tree::read_node(&restored).expect("restored").title.starts_with("Work (backup "));
    }

    #[test]
    fn task_create_writes_a_calendar_task_that_links_back_to_the_page() {
        let t = TempDir::new("task-create");
        let mut s = session(&t);
        let nb = path_of(s.run("notebook.create", &p(&[("name", "Work")])).expect("notebook"));
        let section = tree::child_dirs(&nb).into_iter().next().expect("section");
        let page = path_of(s.run("node.create", &p(&[("parent", &section.to_string_lossy()), ("kind", "page"), ("title", "Budget")])).expect("page"));
        let before = std::fs::read_to_string(tree::page_file(&page).expect("file").1).expect("read");
        let folder = t.path().join("tasks");
        let made = |s: &mut Session, extra: &[(&str, &str)]| {
            let mut params = p(&[("path", &page.to_string_lossy()), ("folder", &folder.to_string_lossy())]);
            params.extend(p(extra));
            s.run_with_origin("task.create", &params, crate::InvocationOrigin::LocalUi)
        };
        let file = path_of(made(&mut s, &[("title", "Send the totals: Q4/2026"), ("due", "2026-12-04"), ("notes", "Check row 7")]).expect("task"));
        assert_eq!(file.file_name().and_then(|n| n.to_str()), Some("Send the totals Q4 2026.ics"));
        let todo = notecraft_formats::ics::parse_todos(&std::fs::read_to_string(&file).expect("read")).pop().expect("a task");
        assert_eq!(todo.summary, "Send the totals: Q4/2026");
        assert_eq!(todo.due, notecraft_formats::ics::parse_date("2026-12-04"));
        assert!(todo.url.starts_with("notecraft:/") && todo.url.contains("budget"), "{}", todo.url);
        assert!(todo.description.starts_with("Check row 7") && todo.description.contains(&todo.url));
        assert_eq!(std::fs::read_to_string(tree::page_file(&page).expect("file").1).expect("read"), before, "the page is not changed");
        let again = path_of(made(&mut s, &[("title", "Send the totals: Q4/2026"), ("link", "false")]).expect("again"));
        assert_ne!(again, file, "a second task does not overwrite the first");
        let todo = notecraft_formats::ics::parse_todos(&std::fs::read_to_string(&again).expect("read")).pop().expect("a task");
        assert!(todo.url.is_empty() && todo.due.is_none());
        assert!(made(&mut s, &[("title", " ")]).is_err(), "a task needs a title");
        assert!(made(&mut s, &[("title", "x"), ("due", "next friday")]).is_err(), "a due day is a date");
        assert!(
            s.run_with_origin(
                "task.create",
                &p(&[("path", &section.to_string_lossy()), ("title", "x"), ("folder", &folder.to_string_lossy())]),
                crate::InvocationOrigin::LocalUi
            )
            .is_err()
        );
    }

    #[test]
    fn date_time_formats_command_validates_and_saves_the_pair() {
        let t = TempDir::new("date-time-formats-command");
        let mut s = session(&t);
        let set = |s: &mut Session, date, time| s.run("settings.date_time_formats.set", &p(&[("date", date), ("time", time)]));
        set(&mut s, "%d/%m/%Y", "%I:%M %p").expect("save both formats");
        let saved = session(&t).settings.date_time_formats();
        assert_eq!(saved.date, "%d/%m/%Y");
        assert_eq!(saved.time, "%I:%M %p");
        assert!(set(&mut s, "%H", "").is_err());
        assert_eq!(session(&t).settings.date_time_formats(), saved);
        set(&mut s, "", "").expect("restore defaults");
        assert_eq!(session(&t).settings.date_time_formats(), Default::default());
    }

    #[test]
    fn ribbon_layout_command_persists_the_selected_layout_only() {
        let t = TempDir::new("ribbon-layout-command");
        let mut s = session(&t);
        let layout = |value| p(&[("layout", value)]);
        s.run("ribbon.layout", &layout("simplified")).expect("select Simplified");
        assert_eq!(session(&t).settings.get("ribbon_layout").as_deref(), Some("simplified"));
        assert!(s.run("ribbon.layout", &layout("unknown")).is_err());
        assert_eq!(session(&t).settings.get("ribbon_layout").as_deref(), Some("simplified"));
        s.run("ribbon.layout", &layout("classic")).expect("restore Classic");
        assert_eq!(session(&t).settings.get("ribbon_layout").as_deref(), Some("classic"));
    }

    /// Issue #667: Draw > Draw with Touch is kept as the setting the window reads at start.
    #[test]
    fn draw_with_touch_command_keeps_the_choice() {
        let t = TempDir::new("draw-with-touch-command");
        let mut s = session(&t);
        let on = |value| p(&[("on", value)]);
        assert_eq!(s.settings.get(DRAW_WITH_TOUCH_KEY), None, "not chosen yet");
        s.run("ink.draw_with_touch", &on("false")).expect("pen only");
        assert_eq!(session(&t).settings.get(DRAW_WITH_TOUCH_KEY).as_deref(), Some("false"));
        assert!(s.run("ink.draw_with_touch", &on("maybe")).is_err());
        assert_eq!(session(&t).settings.get(DRAW_WITH_TOUCH_KEY).as_deref(), Some("false"), "a bad value changes nothing");
        s.run("ink.draw_with_touch", &on("true")).expect("fingers draw");
        assert_eq!(session(&t).settings.get(DRAW_WITH_TOUCH_KEY).as_deref(), Some("true"));
    }

    /// Draw > Pencil Case is kept through its command, which refuses a damaged case whole.
    #[test]
    fn pencil_case_command_keeps_the_case_and_refuses_bad_input() {
        let t = TempDir::new("pencil-case-command");
        let mut s = session(&t);
        let items = "pen=pen:#d02121:30|eraser=stroke|command=lasso";
        s.run("ink.pencil_case", &p(&[("items", items), ("shown", "true"), ("place", "0,175,vertical,left,folded")])).expect("kept");
        let kept = session(&t);
        assert_eq!(kept.settings.get(PENCIL_CASE_KEY).as_deref(), Some(items));
        assert_eq!(kept.settings.get(PENCIL_CASE_SHOWN_KEY).as_deref(), Some("true"));
        assert_eq!(kept.settings.get(PENCIL_CASE_PLACE_KEY).as_deref(), Some("0,175,vertical,left,folded"));
        assert_eq!(kept.settings.get(PENCIL_CASE_AUTO_FOLD_KEY), None, "what is not given is left alone");
        // A pen too thin is kept as the thinnest a pen may be, as the rack keeps it.
        s.run("ink.pencil_case", &p(&[("items", "pen=pen:#d02121:1")])).expect("clamped");
        assert_eq!(session(&t).settings.get(PENCIL_CASE_KEY).as_deref(), Some("pen=pen:#d02121:4"));
        // Shapes go in by name, and a case holds 48 things.
        let full: Vec<String> = (0..PENCIL_CASE_MOST_ITEMS - 1).map(|n| format!("pen=pen:#{n:06x}:30")).chain(["shape=cube".into()]).collect();
        assert_eq!(PENCIL_CASE_MOST_ITEMS, 48);
        s.run("ink.pencil_case", &p(&[("items", &full.join("|"))])).expect("a full case with a shape in it");
        assert_eq!(session(&t).settings.get(PENCIL_CASE_KEY), Some(full.join("|")));
        // A pen that draws dashes is a pen of its own beside the solid one; solid is not written.
        let lines = "pen=pen:#d02121:30|pen=pen:#d02121:30:dashed|pen=highlighter:#ffdd33:140:dotted";
        s.run("ink.pencil_case", &p(&[("items", &format!("{lines}|pen=pen:#202020:30:solid"))])).expect("line types");
        assert_eq!(session(&t).settings.get(PENCIL_CASE_KEY), Some(format!("{lines}|pen=pen:#202020:30")));
        s.run("ink.pencil_case", &p(&[("items", "pen=pen:#d02121:1")])).expect("back to one pen");
        for bad in [
            p(&[("items", "pen=pen:#d02121:30:wavy")]),
            p(&[("items", "shape=blob")]),
            p(&[("items", "shape=cube|shape=cube")]),
            p(&[("items", "pen=pen:#d02121:30|pen=pen:#d02121:30")]),
            p(&[("items", "pen=nonsense")]),
            p(&[("items", "brush=pen:#d02121:30")]),
            p(&[("items", "command=Lasso Select")]),
            p(&[("shown", "yes")]),
            p(&[("place", "1,2,sideways,left,open")]),
            p(&[("items", "eraser=small"), ("auto_fold", "maybe")]),
            p(&[]),
        ] {
            assert!(s.run("ink.pencil_case", &bad).is_err(), "refused: {bad:?}");
        }
        let full: Vec<String> = (0..=PENCIL_CASE_MOST_ITEMS).map(|n| format!("pen=pen:#{n:06x}:30")).collect();
        assert!(s.run("ink.pencil_case", &p(&[("items", &full.join("|"))])).is_err(), "one more than fits is refused");
        let kept = session(&t);
        assert_eq!(kept.settings.get(PENCIL_CASE_KEY).as_deref(), Some("pen=pen:#d02121:4"), "nothing refused was kept");
        assert_eq!(kept.settings.get(PENCIL_CASE_AUTO_FOLD_KEY), None, "a refused call keeps none of its parts");
    }

    #[test]
    fn commands_doc_matches_the_registry() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/commands.md");
        let want = commands_markdown();
        if std::env::var_os("UPDATE_DOCS").is_some() {
            std::fs::write(&path, &want).expect("write docs/commands.md");
        }
        let have = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
        assert_eq!(have, want, "docs/commands.md is out of date; run with UPDATE_DOCS=1");
    }

    fn session(t: &TempDir) -> Session {
        Session::new(&t.path().join("notebooks"), Settings::at(t.path().join("settings").join("s.toml"))).expect("session")
    }

    fn p(pairs: &[(&str, &str)]) -> Params {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    fn text_of(out: Output) -> String {
        match out {
            Output::Text(t) => t,
            other => panic!("expected text, got {other:?}"),
        }
    }

    fn path_of(out: Output) -> PathBuf {
        match out {
            Output::Path(p) => p,
            other => panic!("expected a path, got {other:?}"),
        }
    }

    #[test]
    fn ids_are_unique_and_documented() {
        let mut seen = std::collections::HashSet::new();
        for c in registry() {
            assert!(seen.insert(c.id), "duplicate id {}", c.id);
            assert!(!c.label.is_empty());
            assert!(c.id.contains('.'), "ids are namespaced: {}", c.id);
        }
    }

    /// Issue #292: a save with a name notes it in the page, and the names and their pages can
    /// be listed; a page nobody saved with a name is unknown.
    #[test]
    fn authors_are_noted_by_saves_and_listed() {
        let t = TempDir::new("authors-command");
        let mut s = session(&t);
        let nb = path_of(s.run("notebook.create", &p(&[("name", "Work")])).expect("notebook"));
        let page = nb.join("new-section-1/untitled-page");
        let path = page.to_string_lossy().to_string();
        assert_eq!(text_of(s.run("authors.list", &Params::new()).expect("list")), "(unknown)\t1");
        s.run("page.save", &p(&[("path", &path), ("body", "<p>Hello</p>"), ("author", "Ada")])).expect("save");
        assert_eq!(text_of(s.run("authors.list", &Params::new()).expect("list")), "Ada\t1\n(unknown)\t0");
        assert_eq!(text_of(s.run("authors.find", &p(&[("author", "Ada")])).expect("find")), path);
        assert_eq!(text_of(s.run("authors.find", &Params::new()).expect("find")), "", "no page is unknown now");
        s.run("page.save", &p(&[("path", &path), ("body", "<p>Hello again</p>")])).expect("save without a name");
        assert_eq!(notecraft_store::authors::of(&page).names, ["Ada"], "a save with no name leaves the names as they were");
    }

    /// Issue #283: the meetings of one day in a calendar file, read and nothing written.
    #[test]
    fn calendar_events_lists_one_days_meetings() {
        let t = TempDir::new("calendar-command");
        let mut s = session(&t);
        let file = t.path().join("work.ics");
        std::fs::write(
            &file,
            "BEGIN:VCALENDAR\nBEGIN:VEVENT\nSUMMARY:Review\nDTSTART:20261123T150000Z\nEND:VEVENT\nBEGIN:VEVENT\nSUMMARY:Stand-up\nDTSTART;TZID=Europe/Berlin:20261123T091500\nEND:VEVENT\nBEGIN:VEVENT\nSUMMARY:Later\nDTSTART:20261124T090000Z\nEND:VEVENT\nEND:VCALENDAR\n",
        )
        .expect("fixture");
        let before = std::fs::read(&file).expect("read");
        let f = file.to_string_lossy().to_string();
        let out = text_of(
            s.run_with_origin("calendar.events", &p(&[("file", &f), ("day", "2026-11-23")]), crate::InvocationOrigin::LocalUi).expect("events"),
        );
        assert_eq!(out, "2026-11-23T09:15:00 Europe/Berlin\tStand-up\n2026-11-23T15:00:00Z\tReview");
        assert_eq!(std::fs::read(&file).expect("read"), before, "the file is only read");
        assert!(s.run_with_origin("calendar.events", &p(&[("file", &f), ("day", "23 Nov")]), crate::InvocationOrigin::LocalUi).is_err());
        assert!(s.run_with_origin("calendar.events", &p(&[("file", "/no/such/file.ics")]), crate::InvocationOrigin::LocalUi).is_err());
    }

    #[test]
    fn notebook_installation_is_not_an_app_command() {
        assert!(!registry().iter().any(|command| command.id == "notebook.welcome"));
    }

    /// OneNote gives a new notebook one section and one empty page. NoteCraft does the same,
    /// so the user can start typing instead of building a structure first.
    #[test]
    fn a_new_notebook_starts_with_one_section_and_one_page() {
        let t = TempDir::new("eng-first");
        let mut s = session(&t);
        let _nb = path_of(s.run("notebook.create", &p(&[("name", "Work")])).expect("nb"));
        let tree = s.tree();
        let section = tree.first().and_then(|n| n.children.first()).expect("a section");
        assert_eq!(section.info.title, FIRST_SECTION);
        assert_eq!(section.info.kind, notecraft_model::NodeKind::Section);
        let page = section.children.first().expect("a page");
        assert_eq!(page.info.title, tree::UNTITLED_PAGE);
        assert_eq!(page.info.kind, notecraft_model::NodeKind::Page);
        assert!(page.children.is_empty());
        assert_eq!(tree.first().map(notecraft_store::Node::count), Some(3), "the notebook, the section and the page");
        // The page is real: its title and the date it was started, like a new OneNote page.
        match s.run("page.load", &p(&[("path", page.path.to_str().expect("utf8"))])).expect("load") {
            Output::Page(pg) => {
                // No title key was ever written: `has_title` says so, and the fallback
                // display word is not mistaken for a real title.
                assert!(!pg.has_title, "a page nobody has named yet carries no title key");
                assert_eq!(pg.title, "Untitled page");
                assert!(!pg.body.contains("<h1>"), "the body does not say the title again: {}", pg.body);
                assert!(pg.body.contains("page-date"), "a new page carries its date: {}", pg.body);
            }
            other => panic!("{other:?}"),
        }
        // The page follows the notebook's format.
        let md = path_of(s.run("notebook.create", &p(&[("name", "Notes"), ("format", "cmgfm")])).expect("nb"));
        assert!(
            md.join(notecraft_model::names::slug(FIRST_SECTION)).join(notecraft_model::names::slug(tree::UNTITLED_PAGE)).join("index.md").is_file()
        );
        // `empty=true` is the way to skip it.
        let bare = path_of(s.run("notebook.create", &p(&[("name", "Bare"), ("empty", "true")])).expect("nb"));
        assert_eq!(std::fs::read_dir(&bare).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).count(), 0);
    }

    /// Issue #1106: `paper=none` is written into the page as `none`, so a page that was given no
    /// lines says so in its file, and an empty value still takes the line out.
    #[test]
    fn a_page_given_no_paper_says_none_in_its_file() {
        let t = TempDir::new("engine-paper-none");
        let mut s = session(&t);
        let nb = path_of(s.run("notebook.create", &p(&[("name", "Work")])).expect("notebook"));
        let page = nb.join("new-section-1").join("untitled-page");
        let path = page.to_string_lossy().to_string();
        let text = |s: &mut Session, extra: &[(&str, &str)]| match s.run("page.paper", &p(extra)).expect("paper") {
            Output::Text(t) => t,
            other => panic!("{other:?}"),
        };
        assert_eq!(text(&mut s, &[("path", &path)]), "none none", "a new page has none of its own");
        assert_eq!(page::appearance(&page).expect("read").0, None, "and its file says nothing");
        assert_eq!(text(&mut s, &[("path", &path), ("paper", "college")]), "college none");
        assert_eq!(text(&mut s, &[("path", &path), ("paper", "none")]), "none none");
        assert_eq!(page::appearance(&page).expect("read").0.as_deref(), Some("none"), "none is written, not taken out");
        assert_eq!(text(&mut s, &[("path", &path), ("color", "blue")]), "none blue", "a colour change keeps it");
        assert_eq!(page::appearance(&page).expect("read").0.as_deref(), Some("none"));
        assert_eq!(text(&mut s, &[("path", &path), ("paper", "")]), "none blue");
        assert_eq!(page::appearance(&page).expect("read").0, None, "an empty paper takes the line out");
    }

    /// Issue #269: a page's sheet is set, reported and taken back to Auto, and a size that does
    /// not read is refused rather than written.
    #[test]
    fn a_page_is_given_a_paper_size_and_back_to_auto() {
        let t = TempDir::new("engine-paper-size");
        let mut s = session(&t);
        let nb = path_of(s.run("notebook.create", &p(&[("name", "Work")])).expect("notebook"));
        let page = nb.join("new-section-1").join("untitled-page");
        let path = page.to_string_lossy().to_string();
        let text = |s: &mut Session, extra: &[(&str, &str)]| match s.run("page.paper_size", &p(extra)).expect("paper size") {
            Output::Text(t) => t,
            other => panic!("{other:?}"),
        };
        assert_eq!(text(&mut s, &[("path", &path)]), "auto");
        assert_eq!(text(&mut s, &[("path", &path), ("size", "a5 landscape 10,10,10,10")]), "a5 landscape 10,10,10,10");
        assert_eq!(text(&mut s, &[("path", &path)]), "a5 landscape 10,10,10,10");
        assert!(s.run("page.paper_size", &p(&[("path", &path), ("size", "folio")])).is_err());
        assert_eq!(text(&mut s, &[("path", &path)]), "a5 landscape 10,10,10,10", "a refused size changes nothing");
        assert_eq!(text(&mut s, &[("path", &path), ("size", "auto")]), "auto");
    }

    /// Issue #166: Find Tags lists the tagged lines of a page, a section or every notebook, and
    /// can keep only one tag or only the To Do items not yet ticked.
    #[test]
    fn find_tags_lists_tagged_lines_by_scope_and_filter() {
        let t = TempDir::new("engine-find-tags");
        let mut s = session(&t);
        let nb = path_of(s.run("notebook.create", &p(&[("name", "Work")])).expect("notebook"));
        let section = nb.join("new-section-1");
        let first = section.join("untitled-page");
        let body = "<p>#important Book the room</p><ul><li>plain</li></ul>";
        s.run("page.save", &p(&[("path", &first.to_string_lossy()), ("body", body)])).expect("save");
        let md = path_of(
            s.run("node.create", &p(&[("parent", &section.to_string_lossy()), ("kind", "page"), ("title", "Minutes"), ("format", "cmgfm")]))
                .expect("page"),
        );
        s.run("page.save", &p(&[("path", &md.to_string_lossy()), ("body", "- [x] Write minutes\n- [ ] Fix the build\n\n#question Who owns it?\n")]))
            .expect("save");
        let found = |s: &mut Session, extra: &[(&str, &str)]| match s.run("tags.find", &p(extra)).expect("tags.find") {
            Output::Tagged(found) => found.into_iter().map(|t| (t.tag.id(), t.text, t.done)).collect::<Vec<_>>(),
            other => panic!("{other:?}"),
        };
        let all = found(&mut s, &[]);
        assert_eq!(all.len(), 4, "{all:?}");
        assert_eq!(found(&mut s, &[("scope", &first.to_string_lossy()), ("page", "true")]), vec![("important", "Book the room".to_string(), None)]);
        assert_eq!(found(&mut s, &[("tag", "question")]), vec![("question", "Who owns it?".to_string(), None)]);
        assert_eq!(found(&mut s, &[("unchecked", "true")]), vec![("todo", "Fix the build".to_string(), Some(false))]);
        assert_eq!(found(&mut s, &[("limit", "1")]).len(), 1);
        assert!(s.run("tags.find", &p(&[("tag", "nonsense")])).is_err());
        assert!(s.run("tags.find", &p(&[("unchecked", "maybe")])).is_err());
        assert!(s.run("tags.find", &p(&[("limit", "many")])).is_err());
        let json = crate::json::output_json(&s.run("tags.find", &p(&[("tag", "todo")])).expect("json"));
        assert_eq!(json[0]["label"], "To Do");
        assert_eq!(json[0]["done"], true);
        assert_eq!(json[0]["page"], "Minutes");
        assert_eq!(json[0]["block"], 0);
    }

    /// Issue #127: Search all pages finds pages in a notebook opened from another folder, once
    /// each, with the limit applied to every notebook together.
    #[test]
    fn search_finds_pages_in_a_notebook_opened_from_elsewhere() {
        let t = TempDir::new("engine-search-elsewhere");
        let settings = Settings::at(t.path().join("settings").join("s.toml"));
        let mut s = Session::new(&t.path().join("notebooks"), settings.clone()).expect("session");
        let here = path_of(s.run("notebook.create", &p(&[("name", "Here")])).expect("notebook"));
        let here_page = here.join("new-section-1").join("untitled-page");
        s.run("page.save", &p(&[("path", &here_page.to_string_lossy()), ("body", "<p>shared_token here</p>")])).expect("save");

        let away = t.path().join("away");
        std::fs::create_dir_all(&away).expect("dir");
        let mut other = Session::new(&away, settings.clone()).expect("other session");
        let made = path_of(other.run("notebook.create", &p(&[("name", "Elsewhere")])).expect("notebook"));
        let away_page = made.join("new-section-1").join("untitled-page");
        other
            .run("page.save", &p(&[("path", &away_page.to_string_lossy()), ("body", "<p>external_unique_token and shared_token</p>")]))
            .expect("save");
        s.run_with_origin("notebook.open", &p(&[("path", &made.to_string_lossy())]), crate::InvocationOrigin::LocalUi).expect("open");

        let hits = |s: &mut Session, q: &str, limit: &str| match s.run("search.query", &p(&[("q", q), ("limit", limit)])).expect("search") {
            Output::Hits(h) => h,
            other => panic!("{other:?}"),
        };
        let found = hits(&mut s, "external_unique_token", "10");
        assert_eq!(found.len(), 1, "the page in the notebook opened from elsewhere is found: {found:?}");
        assert_eq!(hits(&mut s, "shared_token", "10").len(), 2, "a page in each notebook, each once");
        assert_eq!(hits(&mut s, "shared_token", "1").len(), 1, "the limit is for all the notebooks together");
    }

    #[test]
    fn a_notebook_from_elsewhere_opens_beside_the_others_and_stays_open() {
        let t = TempDir::new("engine-open-elsewhere");
        let settings = Settings::at(t.path().join("settings").join("s.toml"));
        let mut s = Session::new(&t.path().join("notebooks"), settings.clone()).expect("session");
        s.run("notebook.create", &p(&[("name", "Here")])).expect("notebook");

        // A notebook in a folder of its own, nowhere near the notebooks folder.
        let away = t.path().join("away");
        std::fs::create_dir_all(&away).expect("dir");
        let mut other = Session::new(&away, settings.clone()).expect("other session");
        let made = path_of(other.run("notebook.create", &p(&[("name", "Elsewhere")])).expect("notebook"));

        s.run_with_origin("notebook.open", &p(&[("path", &made.to_string_lossy())]), crate::InvocationOrigin::LocalUi).expect("open");
        let titles: Vec<String> = s.tree().iter().map(|n| n.info.title.clone()).collect();
        assert_eq!(titles, vec!["Here".to_string(), "Elsewhere".to_string()], "both, the opened one last");
        // Its pages can be reached, which means paths inside it resolve.
        // Built with `join`, not with slashes: a Windows verbatim path (`\?\C:\...`) does
        // not accept forward slashes, and the canonical paths here are verbatim.
        let page = made.join("new-section-1").join("untitled-page");
        let loaded = s.run("page.load", &p(&[("path", &page.to_string_lossy())]));
        assert!(loaded.is_ok(), "a page inside the opened notebook: {loaded:?}");

        // It is remembered: a new session on the same settings has it too.
        let again = Session::new(&t.path().join("notebooks"), settings.clone()).expect("again");
        assert_eq!(again.tree().len(), 2, "still open next time");
        assert_eq!(again.opened_elsewhere().len(), 1);

        // Closing puts it away without touching the folder.
        s.run_with_origin("notebook.close", &p(&[("path", &made.to_string_lossy())]), crate::InvocationOrigin::LocalUi).expect("close");
        assert_eq!(s.tree().len(), 1, "back to the one in the notebooks folder");
        assert!(made.is_dir(), "the folder is still there");
        // What is not a notebook is refused, and so is nothing at all.
        assert!(
            s.run_with_origin("notebook.open", &p(&[("path", &t.path().join("away").to_string_lossy())]), crate::InvocationOrigin::LocalUi).is_err()
        );
        assert!(s.run_with_origin("notebook.open", &p(&[("path", "no/such/folder")]), crate::InvocationOrigin::LocalUi).is_err());
    }

    /// A notebook with one page, and that page's folder as a string.
    fn one_page(t: &TempDir) -> (Session, String) {
        let settings = Settings::at(t.path().join("settings").join("s.toml"));
        let mut s = Session::new(&t.path().join("notebooks"), settings).expect("session");
        let made = path_of(s.run("notebook.create", &p(&[("name", "Here")])).expect("notebook"));
        let page = made.join("new-section-1").join("untitled-page");
        (s, page.to_string_lossy().into_owned())
    }

    /// Attaches a picture and shows it in the page, so there is an `<img>` for its alt text.
    fn show_picture(s: &mut Session, page: &str, name: &str) {
        s.attach_bytes(page, name, b"not really a picture").expect("picture");
        let body = format!("<p>Notes</p><img src=\"assets/{name}\">");
        notecraft_store::page::save_body(std::path::Path::new(page), &body).expect("the page shows the picture");
    }

    #[test]
    fn alt_text_is_written_into_the_page_markup_and_cleared_when_empty() {
        let t = TempDir::new("engine-alt-text");
        let (mut s, page) = one_page(&t);
        show_picture(&mut s, &page, "receipt.png");
        s.run("alt.set", &p(&[("path", &page), ("picture", "receipt.png"), ("text", "  a bakery receipt  ")])).expect("alt text");
        let body = || notecraft_store::page::load_page(std::path::Path::new(&page)).expect("the page").body;
        assert!(body().contains(r#"<img src="assets/receipt.png" alt="a bakery receipt">"#), "trimmed, in the img tag: {}", body());
        assert!(!std::path::Path::new(&page).join("assets").join("receipt.png.alt.txt").exists(), "no alt file beside the picture");
        s.run("alt.set", &p(&[("path", &page), ("picture", "receipt.png"), ("text", "")])).expect("cleared");
        assert!(body().contains(r#"alt="""#), "an empty text leaves an empty alt: {}", body());
    }

    #[test]
    fn alt_text_must_name_a_picture_the_page_shows() {
        let t = TempDir::new("engine-alt-missing");
        let (mut s, page) = one_page(&t);
        show_picture(&mut s, &page, "receipt.png");
        assert!(s.run("alt.set", &p(&[("path", &page), ("picture", "missing.png"), ("text", "x")])).is_err(), "no such picture");
        assert!(s.run("alt.set", &p(&[("path", &page), ("picture", "../escape.png"), ("text", "x")])).is_err(), "a name, not a path");
        s.attach_bytes(&page, "unshown.png", b"not really a picture").expect("picture");
        assert!(s.run("alt.set", &p(&[("path", &page), ("picture", "unshown.png"), ("text", "x")])).is_err(), "a picture the page does not show");
    }

    #[test]
    fn alt_text_is_found_by_search_once_it_is_written() {
        let t = TempDir::new("engine-alt-search");
        let (mut s, page) = one_page(&t);
        show_picture(&mut s, &page, "receipt.png");
        s.run("alt.set", &p(&[("path", &page), ("picture", "receipt.png"), ("text", "a bakery receipt")])).expect("alt text");
        let hits = match s.run("search.query", &p(&[("q", "bakery")])).expect("search") {
            Output::Hits(h) => h,
            other => panic!("{other:?}"),
        };
        assert_eq!(hits.len(), 1, "the page with the picture is found by its alt text");
        assert_eq!(hits[0].source, notecraft_store::search::Source::Alt);
    }

    #[test]
    fn ocr_says_how_to_set_up_the_models_when_none_are_set() {
        let t = TempDir::new("engine-ocr-setup");
        let (mut s, page) = one_page(&t);
        let err = s.run("ocr.refresh", &p(&[("path", &page)])).expect_err("no models set");
        assert!(format!("{err:?}").contains("ocr_models"), "the message names the setting: {err:?}");
    }

    /// The real OCR job on a picture in the repository's demo art: the first run reads it, the
    /// second run keeps the result. Needs NOTECRAFT_OCR_MODELS (the folder with the two ONNX files).
    #[test]
    #[ignore = "needs NOTECRAFT_OCR_MODELS; run with --ignored"]
    fn ocr_reads_a_picture_once_and_keeps_it_when_it_is_unchanged() {
        let models = std::env::var("NOTECRAFT_OCR_MODELS").expect("set NOTECRAFT_OCR_MODELS");
        let t = TempDir::new("engine-ocr-run");
        let (mut s, page) = one_page(&t);
        s.settings.set("ocr_models", &models).expect("the models setting");
        let picture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("assets").join("demo").join("ocr-receipt.png");
        s.attach_bytes(&page, "receipt.png", &std::fs::read(&picture).expect("the demo picture")).expect("picture");
        let first = text_of(s.run("ocr.refresh", &p(&[("path", &page)])).expect("first read"));
        assert_eq!(first, "1 read, 0 unchanged");
        assert!(std::path::Path::new(&page).join("assets").join("receipt.png.ocr.json").is_file(), "the OCR file is written");
        let second = text_of(s.run("ocr.refresh", &p(&[("path", &page)])).expect("second read"));
        assert_eq!(second, "0 read, 1 unchanged");
    }

    /// A file of this repository, for tests that read the real models and the real fixtures.
    fn repo_file(path: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(path)
    }

    #[test]
    fn a_picture_that_cannot_be_read_does_not_stop_the_rest_of_the_page() {
        let t = TempDir::new("engine-ocr-bad-picture");
        let (mut s, page) = one_page(&t);
        s.settings.set("ocr_models", &repo_file("assets/models/ocr").to_string_lossy()).expect("the models setting");
        let receipt = std::fs::read(repo_file("crates/ocr/tests/fixtures/mvp-smoke/smoke/p-001.png")).expect("the receipt fixture");
        // Pictures are read in name order: one that cannot be read comes before the good one, one after.
        for (name, bytes) in [("a-broken.png", b"not a picture".as_slice()), ("receipt.png", &receipt), ("z-broken.png", b"nor is this")] {
            s.attach_bytes(&page, name, bytes).expect("picture");
        }
        let ink = write_ink(&page, notecraft_ink::Tool::Highlighter);
        let assets = std::path::Path::new(&page).join("assets");

        let err = s.run("ocr.refresh", &p(&[("path", &page)])).expect_err("two pictures were not read").to_string();
        assert!(err.contains("a-broken.png") && err.contains("z-broken.png"), "every picture that failed is named: {err}");
        assert!(err.starts_with("2 read, 0 unchanged, 2 failed"), "and what was read is counted: {err}");
        let text = notecraft_ocr::current_text(&assets.join("receipt.png")).expect("the receipt").expect("the good picture was read");
        assert!(text.contains("Sourdough 6.00"), "{text}");
        let hash = notecraft_ocr::fingerprint(&std::fs::read(&ink).expect("the ink"));
        assert!(notecraft_ocr::saved_at(&ink_companion(std::path::Path::new(&page), "ink.svg"), &hash).is_some(), "the ink was read too");

        // A repaired picture is read the next time, and what was read before is kept.
        std::fs::write(assets.join("a-broken.png"), &receipt).expect("repair one");
        std::fs::remove_file(assets.join("z-broken.png")).expect("remove the other");
        assert_eq!(text_of(s.run("ocr.refresh", &p(&[("path", &page)])).expect("nothing fails now")), "1 read, 2 unchanged");
    }

    #[test]
    fn a_drawing_whose_text_cannot_be_kept_does_not_stop_the_next_one() {
        let t = TempDir::new("engine-ocr-bad-ink");
        let (mut s, page) = one_page(&t);
        let models = t.path().join("models");
        std::fs::create_dir_all(&models).expect("the models folder");
        s.settings.set("ocr_models", &models.to_string_lossy()).expect("the models setting");
        show_picture(&mut s, &page, "receipt.png");
        notecraft_ocr::refresh_companion(&Receipt, &std::path::Path::new(&page).join("assets/receipt.png")).expect("read before");
        let ink = write_ink(&page, notecraft_ink::Tool::Highlighter);
        std::fs::copy(&ink, ink.with_file_name("a-first.svg")).expect("a drawing before it");
        std::fs::create_dir_all(ink_companion(std::path::Path::new(&page), "a-first.svg")).expect("a folder in the way of its text");
        let err = s.run("ocr.refresh", &p(&[("path", &page)])).expect_err("one drawing failed").to_string();
        assert!(err.starts_with("1 read, 1 unchanged, 1 failed: a-first.svg: "), "{err}");
        assert!(ink_companion(std::path::Path::new(&page), "ink.svg").is_file(), "the next drawing was read");
    }

    #[test]
    fn models_that_do_not_load_are_reported_once_and_not_as_a_bad_picture() {
        let t = TempDir::new("engine-ocr-no-models");
        let (mut s, page) = one_page(&t);
        let models = t.path().join("models");
        std::fs::create_dir_all(&models).expect("an empty models folder");
        s.settings.set("ocr_models", &models.to_string_lossy()).expect("the models setting");
        show_picture(&mut s, &page, "one.png");
        s.attach_bytes(&page, "two.png", b"not really a picture").expect("picture");
        let err = s.run("ocr.refresh", &p(&[("path", &page)])).expect_err("no models").to_string();
        assert!(!err.contains("one.png") && !err.contains("two.png") && !err.contains("failed:"), "the pictures are not blamed: {err}");
    }

    /// Gives the same lines for every picture: test data in place of the models, through the
    /// reader boundary the OCR crate has for engines to plug into.
    struct Receipt;

    impl notecraft_ocr::PictureReader for Receipt {
        fn read_picture(&self, _path: &std::path::Path) -> Result<Vec<notecraft_ocr::Line>, notecraft_ocr::OcrError> {
            let corner = notecraft_ocr::Point { x: 0.0, y: 0.0 };
            Ok(vec![notecraft_ocr::Line::new("Sourdough 6.00", [corner; 4], None)?, notecraft_ocr::Line::new("Flat white 4.50", [corner; 4], None)?])
        }
    }

    #[test]
    fn picture_text_gives_what_was_read_while_the_picture_is_unchanged() {
        let t = TempDir::new("engine-ocr-text");
        let (mut s, page) = one_page(&t);
        show_picture(&mut s, &page, "receipt.png");
        let err = s.run("ocr.text", &p(&[("path", &page), ("picture", "receipt.png")])).expect_err("never read, no models");
        assert!(format!("{err:?}").contains("ocr_models"), "the message says how to set it up: {err:?}");
        let picture = std::path::Path::new(&page).join("assets").join("receipt.png");
        notecraft_ocr::refresh_companion(&Receipt, &picture).expect("read when the page was opened");
        let text = text_of(s.run("ocr.text", &p(&[("path", &page), ("picture", "assets/receipt.png")])).expect("the text"));
        assert_eq!(text, "Sourdough 6.00\nFlat white 4.50");
        assert_eq!(std::fs::read(&picture).expect("the picture"), b"not really a picture", "the picture is not changed");
        std::fs::write(&picture, b"a new picture").expect("the picture changes");
        assert_eq!(picture_text(None, &picture), Err(PictureTextError::NotSetUp), "an old reading is not given for a new picture");
    }

    /// Writes a page's ink file with one stroke drawn with `tool` across (100, 50) to (180, 50).
    fn write_ink(page: &str, tool: notecraft_ink::Tool) -> std::path::PathBuf {
        let mut drawing = notecraft_ink::Drawing::new(600.0, 800.0);
        let mut stroke = notecraft_ink::Stroke::new(tool, notecraft_ink::Rgb::BLACK, 3.0);
        stroke.dabs = vec![notecraft_ink::Dab::new(100.0, 50.0, 1.0), notecraft_ink::Dab::new(180.0, 50.0, 1.0)];
        drawing.strokes.push(stroke);
        let file = std::path::Path::new(page).join("ink.svg");
        std::fs::write(&file, notecraft_ink::svg::write(&drawing, notecraft_ink::svg::Flavour::Editable)).expect("the ink file");
        file
    }

    #[test]
    fn handwriting_is_read_once_and_kept_while_the_ink_is_unchanged() {
        // Highlighter alone is not writing: it is kept as read with no text, without the models, so
        // an empty models folder is enough to show the ink is read once and then left alone.
        let t = TempDir::new("engine-ocr-ink-highlighter");
        let (mut s, page) = one_page(&t);
        let models = t.path().join("models");
        std::fs::create_dir_all(&models).expect("the models folder");
        s.settings.set("ocr_models", &models.to_string_lossy()).expect("the models setting");
        let ink = write_ink(&page, notecraft_ink::Tool::Highlighter);
        let first = text_of(s.run("ocr.refresh", &p(&[("path", &page)])).expect("first read"));
        assert_eq!(first, "1 read, 0 unchanged");
        let companion = ink_companion(std::path::Path::new(&page), "ink.svg");
        let hash = notecraft_ocr::fingerprint(&std::fs::read(&ink).expect("the ink"));
        let saved = notecraft_ocr::saved_at(&companion, &hash).expect("the reading is kept with the ink's fingerprint");
        assert_eq!(saved.text, "");
        assert!(saved.lines.is_empty());
        let second = text_of(s.run("ocr.refresh", &p(&[("path", &page)])).expect("second read"));
        assert_eq!(second, "0 read, 1 unchanged");
        assert!(std::fs::read_to_string(&ink).expect("the ink").contains("<svg"), "the drawing is not changed");
    }

    #[test]
    fn handwriting_that_cannot_be_read_keeps_no_reading() {
        let t = TempDir::new("engine-ocr-ink-pen");
        let (mut s, page) = one_page(&t);
        let models = t.path().join("models");
        std::fs::create_dir_all(&models).expect("the models folder");
        s.settings.set("ocr_models", &models.to_string_lossy()).expect("the models setting");
        write_ink(&page, notecraft_ink::Tool::Pen);
        let err = s.run("ocr.refresh", &p(&[("path", &page)])).expect_err("the models folder is empty");
        assert!(!format!("{err:?}").is_empty());
        assert!(!ink_companion(std::path::Path::new(&page), "ink.svg").exists(), "no reading is kept for writing that was not read");
    }

    #[test]
    fn picture_text_refuses_a_name_outside_the_assets_folder() {
        let t = TempDir::new("engine-ocr-text-outside");
        let (mut s, page) = one_page(&t);
        for name in ["../secret.png", "a/b.png", "..", ""] {
            assert!(s.run("ocr.text", &p(&[("path", &page), ("picture", name)])).is_err(), "{name:?} is refused");
        }
    }

    #[test]
    fn a_picture_that_cannot_be_read_says_so() {
        let t = TempDir::new("engine-ocr-text-missing");
        let (mut s, page) = one_page(&t);
        let err = s.run("ocr.text", &p(&[("path", &page), ("picture", "missing.png")])).expect_err("no such picture");
        assert!(format!("{err:?}").contains("missing.png"), "{err:?}");
    }

    #[test]
    fn a_notebook_linked_into_the_notebooks_folder_opens_its_pages() {
        // A folder linked into the notebooks folder (a Windows junction, or a symbolic link elsewhere) is
        // followed like any other folder: its pages open through the link.
        let t = TempDir::new("engine-linked-notebook");
        // The real place of the temporary folder: on some systems its path goes through a link itself.
        let base = std::fs::canonicalize(t.path()).expect("the temporary folder's real place");
        let settings = Settings::at(base.join("settings").join("s.toml"));
        let root = base.join("notebooks");
        let mut away = Session::new(&base.join("away-root"), settings.clone()).expect("away session");
        let made = path_of(away.run("notebook.create", &p(&[("name", "Away")])).expect("notebook"));
        let page = made.join("new-section-1").join("untitled-page");
        let mut s = Session::new(&root, settings.clone()).expect("session");
        std::fs::create_dir_all(&root).expect("notebooks folder");
        let link = root.join("linked-away");
        #[cfg(windows)]
        let linked = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&link).arg(&made).status().expect("mklink").success();
        #[cfg(not(windows))]
        let linked = std::os::unix::fs::symlink(&made, &link).is_ok();
        assert!(linked, "the link was made");
        let through_link = link.join("new-section-1").join("untitled-page");
        let opened = s.run_with_origin("open.page", &p(&[("path", &through_link.to_string_lossy())]), crate::InvocationOrigin::LocalUi);
        assert!(opened.is_ok(), "a page reached through a link opens: {opened:?}");
        let loaded =
            s.run_with_origin("page.load", &p(&[("path", &path_of(opened.expect("opened")).to_string_lossy())]), crate::InvocationOrigin::LocalUi);
        assert!(loaded.is_ok(), "the linked page loads: {loaded:?}");
        let _ = page;
    }

    #[test]
    fn a_page_typed_through_another_spelling_of_the_notebooks_folder_keeps_its_real_place() {
        // On Windows CI the temporary folder has a short name, so a path typed in the test (or a command line)
        // differs in spelling from the real place the session holds. A page inside a notebook must come back at
        // its real place, or the window cannot follow the links on it.
        let t = TempDir::new("engine-spelling");
        let base = std::fs::canonicalize(t.path()).expect("the temporary folder's real place");
        let settings = Settings::at(base.join("settings").join("s.toml"));
        let root = base.join("notebooks");
        let mut s = Session::new(&root, settings.clone()).expect("session");
        let made = path_of(s.run("notebook.create", &p(&[("name", "Here")])).expect("notebook"));
        // Another spelling of the same folder: a junction (Windows) or a symbolic link (elsewhere).
        let alias = base.join("alias-of-notebooks");
        #[cfg(windows)]
        let aliased = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&alias).arg(&root).status().expect("mklink").success();
        #[cfg(not(windows))]
        let aliased = std::os::unix::fs::symlink(&root, &alias).is_ok();
        assert!(aliased, "the alias was made");
        let typed = alias.join(made.strip_prefix(&root).expect("the notebook is in the folder")).join("new-section-1").join("untitled-page");
        let shown = s.page_to_show(&typed.to_string_lossy()).expect("the page shows");
        assert!(shown.starts_with(&root), "a page inside a notebook is answered at its real place: {shown:?}");
    }

    #[test]
    fn open_page_finds_the_page_for_a_notebook_a_section_or_a_page() {
        let t = TempDir::new("engine-open-page");
        let settings = Settings::at(t.path().join("settings").join("s.toml"));
        let root = t.path().join("notebooks");
        let mut s = Session::new(&root, settings.clone()).expect("session");
        let here = path_of(s.run("notebook.create", &p(&[("name", "Here")])).expect("notebook"));
        let section = here.join("new-section-1");
        let page = section.join("untitled-page");
        let open = |s: &mut Session, path: &str| s.run_with_origin("open.page", &p(&[("path", path)]), crate::InvocationOrigin::LocalUi).map(path_of);

        // A notebook and a section give their first page; a page is itself. Relative or full.
        assert_eq!(open(&mut s, "here").expect("notebook"), page);
        assert_eq!(open(&mut s, "here/new-section-1").expect("section"), page);
        assert_eq!(open(&mut s, &section.to_string_lossy()).expect("full section path"), page);
        assert_eq!(open(&mut s, &page.to_string_lossy()).expect("page"), page);

        // A notebook that was put away is opened again.
        s.run_with_origin("notebook.close", &p(&[("path", &here.to_string_lossy())]), crate::InvocationOrigin::LocalUi).expect("close");
        assert!(s.tree().is_empty());
        assert_eq!(open(&mut s, "here").expect("closed notebook"), page);
        assert_eq!(s.tree().len(), 1, "opened again");

        // A notebook kept somewhere else is opened beside the others, even from one of its pages.
        let away = t.path().join("away");
        let made = path_of(Session::new(&away, settings.clone()).expect("other").run("notebook.create", &p(&[("name", "Elsewhere")])).expect("nb"));
        let away_page = made.join("new-section-1").join("untitled-page");
        assert_eq!(open(&mut s, &away_page.to_string_lossy()).expect("page elsewhere"), away_page);
        assert_eq!(s.opened_elsewhere(), std::slice::from_ref(&made));
        assert_eq!(s.tree().len(), 2);

        // Nothing to show is an error, not an empty window.
        let bare = path_of(s.run("notebook.create", &p(&[("name", "Bare"), ("empty", "true")])).expect("bare"));
        let e = open(&mut s, &bare.to_string_lossy()).err().map(|e| e.to_string()).unwrap_or_default();
        assert!(e.contains("no page"), "{e}");
        assert!(open(&mut s, "no/such/page").is_err());
        // A folder that is not part of any notebook is refused rather than turned into one.
        std::fs::create_dir_all(t.path().join("loose")).expect("dir");
        assert!(open(&mut s, &t.path().join("loose").to_string_lossy()).is_err());
        assert!(!t.path().join("loose").join("_node.toml").exists());
    }

    #[test]
    fn a_notebook_in_the_notebooks_folder_can_be_closed_and_reopened() {
        let t = TempDir::new("engine-close-root-notebook");
        let settings = Settings::at(t.path().join("settings").join("s.toml"));
        let mut s = Session::new(&t.path().join("notebooks"), settings.clone()).expect("session");
        let made = path_of(s.run("notebook.create", &p(&[("name", "Testing")])).expect("notebook"));
        let metadata = made.join("_node.toml");
        let original = std::fs::read(&metadata).expect("notebook metadata exists");

        assert!(
            matches!(s.run_with_origin("notebook.close", &p(&[("path", &made.to_string_lossy())]), crate::InvocationOrigin::LocalUi).expect("close"), Output::Text(result) if result == "closed")
        );
        assert!(s.tree().is_empty(), "the notebook is put away from the tree");
        assert_eq!(std::fs::read(&metadata).expect("notebook remains on disk"), original, "its files are untouched");

        let mut again = Session::new(&t.path().join("notebooks"), settings).expect("reopen session");
        assert!(again.tree().is_empty(), "the closed notebook stays put away after restart");
        again.run_with_origin("notebook.open", &p(&[("path", &made.to_string_lossy())]), crate::InvocationOrigin::LocalUi).expect("reopen notebook");
        assert_eq!(again.tree().first().map(|n| n.info.title.as_str()), Some("Testing"));
    }

    #[test]
    fn opening_an_empty_folder_initializes_a_notebook_but_leaves_other_folders_alone() {
        let t = TempDir::new("engine-open-empty-folder");
        let mut s = session(&t);
        let empty = t.path().join("Testing");
        std::fs::create_dir(&empty).expect("empty folder");

        let opened = path_of(
            s.run_with_origin("notebook.open", &p(&[("path", &empty.to_string_lossy())]), crate::InvocationOrigin::LocalUi)
                .expect("open empty folder"),
        );
        assert_eq!(opened, empty.canonicalize().expect("canonical path"));
        assert_eq!(s.tree().first().map(|n| n.info.title.as_str()), Some("Testing"));
        assert!(opened.join("_node.toml").is_file(), "the chosen folder is now a notebook");
        assert_eq!(std::fs::read_dir(&opened).expect("read notebook").count(), 1, "it remains empty apart from notebook metadata");

        let ordinary = t.path().join("Ordinary");
        std::fs::create_dir(&ordinary).expect("ordinary folder");
        let keep = ordinary.join("keep.txt");
        std::fs::write(&keep, "leave this file alone").expect("write user file");
        assert!(s.run_with_origin("notebook.open", &p(&[("path", &ordinary.to_string_lossy())]), crate::InvocationOrigin::LocalUi).is_err());
        assert_eq!(std::fs::read_to_string(&keep).expect("preserved file"), "leave this file alone");
        assert!(!ordinary.join("_node.toml").exists(), "an ordinary nonempty folder stays untouched");
    }

    /// SUP-002: pages that sit next to each other in their numbers can be renumbered ten apart,
    /// which makes room for a page between them.
    #[test]
    fn renumbering_a_section_makes_room_between_adjacent_pages() {
        let t = TempDir::new("engine-renumber");
        let mut s = session(&t);
        s.run("notebook.create", &p(&[("name", "Work")])).expect("notebook");
        let section = "work/new-section-1";
        for (title, order) in [("First", "11"), ("Second", "12")] {
            s.run("node.create", &p(&[("parent", section), ("kind", "page"), ("title", title), ("order", order)])).expect("page");
        }
        s.run("node.renumber", &p(&[("path", section)])).expect("renumber the section");
        s.run("node.create", &p(&[("parent", section), ("kind", "page"), ("title", "Middle"), ("order", "25")])).expect("between");
        let tree = text_of(s.run("tree.read", &p(&[("path", section)])).expect("tree"));
        let titles: Vec<&str> = tree.lines().filter_map(|l| l.trim().split("  [").next()).skip(1).collect();
        assert_eq!(titles, vec!["Untitled page", "First", "Middle", "Second"], "the page lands between its neighbours:\n{tree}");
    }

    #[test]
    fn a_page_can_be_slipped_between_two_others() {
        let t = TempDir::new("engine-order");
        let mut s = session(&t);
        s.run("notebook.create", &p(&[("name", "Work")])).expect("notebook");
        let section = "work/new-section-1";
        for title in ["First", "Second"] {
            s.run("node.create", &p(&[("parent", section), ("kind", "page"), ("title", title)])).expect("page");
        }
        // The section already has the page a new notebook starts with, so the three pages
        // are numbered 10, 20 and 30: 25 slips one between the second and the third.
        s.run("node.create", &p(&[("parent", section), ("kind", "page"), ("title", "Middle"), ("order", "25")])).expect("between");
        let tree = text_of(s.run("tree.read", &p(&[("path", section)])).expect("tree"));
        let titles: Vec<&str> = tree.lines().filter_map(|l| l.trim().split("  [").next()).skip(1).collect();
        assert_eq!(
            titles,
            vec!["Untitled page", "First", "Middle", "Second"],
            "the new page sits where it was asked for:
{tree}"
        );
        assert!(s.run("node.create", &p(&[("parent", section), ("kind", "page"), ("title", "Bad"), ("order", "soon")])).is_err());
    }

    /// `node.create` for a page with no `title` at all, or a blank one, is the "Add Page"
    /// case: it must not be confused with a real title that happens to say "Untitled page".
    #[test]
    fn a_page_added_with_no_title_is_untitled() {
        let t = TempDir::new("engine-untitled");
        let mut s = session(&t);
        s.run("notebook.create", &p(&[("name", "Work"), ("empty", "true"), ("format", "cmgfm")])).expect("notebook");
        let sec = path_of(s.run("node.create", &p(&[("parent", "work"), ("kind", "section"), ("title", "Notes")])).expect("section"));
        let sec = sec.to_str().expect("utf8");
        let page = path_of(s.run("node.create", &p(&[("parent", sec), ("kind", "page"), ("order", "40")])).expect("page"));
        match s.run("page.load", &p(&[("path", page.to_str().expect("utf8"))])).expect("load") {
            Output::Page(pg) => {
                assert!(!pg.has_title, "nothing was typed for it, so it carries no title key");
                assert_eq!(pg.title, "Untitled page");
            }
            other => panic!("{other:?}"),
        }
        let info = notecraft_store::tree::read_node(&page).expect("node info");
        assert_eq!(info.title, "Untitled page", "the tree shows the same fallback");
        assert_eq!(info.order, 40, "an untitled page still takes the order it was asked for");
        let text = std::fs::read_to_string(page.join("index.md")).expect("page file");
        assert!(!text.contains("title:"), "no title key was written at all:\n{text}");

        // A blank title is the same as no title at all.
        let blank = path_of(s.run("node.create", &p(&[("parent", sec), ("kind", "page"), ("title", "   ")])).expect("page"));
        match s.run("page.load", &p(&[("path", blank.to_str().expect("utf8"))])).expect("load") {
            Output::Page(pg) => assert!(!pg.has_title, "a blank title is treated as none"),
            other => panic!("{other:?}"),
        }

        // A section or section group still needs a real title.
        assert!(matches!(s.run("node.create", &p(&[("parent", "work"), ("kind", "section")])), Err(EngineError::MissingParam("title"))));

        // The page stops being untitled the moment it is given a real title, the same way
        // typing a name into the title area would.
        s.run("node.title", &p(&[("path", page.to_str().expect("utf8")), ("title", "Shopping List")])).expect("rename");
        match s.run("page.load", &p(&[("path", page.to_str().expect("utf8"))])).expect("load") {
            Output::Page(pg) => {
                assert!(pg.has_title, "a title was just given to it");
                assert_eq!(pg.title, "Shopping List");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_page_remembers_how_its_boxes_are_arranged() {
        let t = TempDir::new("engine-boxes");
        let mut s = session(&t);
        s.run("notebook.create", &p(&[("name", "Work"), ("format", "cmgfm")])).expect("notebook");
        let path = "work/new-section-1/untitled-page";
        let page = p(&[("path", path)]);
        let save = |s: &mut Session, body: &str| {
            s.run("page.save", &p(&[("path", path), ("body", body)])).expect("save");
        };
        save(&mut s, "one\n\ntwo\n\nthree\n");
        assert_eq!(text_of(s.run("page.containers", &page).expect("read")), "", "a page nobody arranged is one column");

        let set = p(&[("path", path), ("boxes", "0,0,420,2; 460,24,300,1")]);
        assert_eq!(text_of(s.run("page.containers", &set).expect("set")), "0,0,420,2; 460,24,300,1");
        assert_eq!(text_of(s.run("page.containers", &page).expect("read")), "0,0,420,2; 460,24,300,1");

        // The boxes are elements in the page's own text, so what the window shows is what the
        // file says, and the file opens as boxes anywhere that reads it.
        let file = s.resolve(path).expect("path").join("index.md");
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        assert_eq!(text.matches("class=\"nc-box\"").count(), 2, "one element per box:\n{text}");
        assert!(text.contains("data-x=\"460\" data-y=\"24\" data-width=\"300\""), "with its place:\n{text}");
        assert!(!text.contains("containers:"), "and not on a line in the front matter:\n{text}");

        // A body written with the boxes in it keeps them. A plain body is one column.
        let body = match s.run("page.load", &page).expect("load") {
            Output::Page(p) => p.body,
            other => panic!("not a page: {other:?}"),
        };
        assert!(body.contains("nc-box"), "the page's body carries them:\n{body}");
        save(&mut s, &body);
        assert_eq!(text_of(s.run("page.containers", &page).expect("read")), "0,0,420,2; 460,24,300,1", "saving the body as it is keeps them");
        save(&mut s, "one\n\ntwo\n\nthree\n");
        assert_eq!(text_of(s.run("page.containers", &page).expect("read")), "", "a plain body is one column");

        // Counts that do not match the blocks are refused, and so is a box line that is not one.
        assert!(s.run("page.containers", &p(&[("path", path), ("boxes", "0,0,420,5")])).is_err());
        assert!(s.run("page.containers", &p(&[("path", path), ("boxes", "sideways")])).is_err());

        // An empty list puts an arranged page back in one column.
        s.run("page.containers", &set).expect("set again");
        assert_eq!(text_of(s.run("page.containers", &p(&[("path", path), ("boxes", "")])).expect("clear")), "");
        assert!(!std::fs::read_to_string(&file).unwrap_or_default().contains("nc-box"));
    }

    #[test]
    fn a_page_can_be_told_which_way_it_reads() {
        let t = TempDir::new("engine-dir");
        let mut s = session(&t);
        s.run("notebook.create", &p(&[("name", "Work"), ("format", "cmgfm")])).expect("notebook");
        let page = p(&[("path", "work/new-section-1/untitled-page")]);
        assert_eq!(text_of(s.run("page.direction", &page).expect("read")), "auto", "nobody has said yet");

        let set = p(&[("path", "work/new-section-1/untitled-page"), ("dir", "rtl")]);
        s.run("page.direction", &set).expect("set");
        assert_eq!(text_of(s.run("page.direction", &page).expect("read")), "rtl");
        // It is in the file, so it travels with the folder.
        let file = s.resolve("work/new-section-1/untitled-page").expect("path").join("index.md");
        let text = std::fs::read_to_string(&file).expect("read");
        assert!(text.contains("dir: rtl"), "{text}");

        // Saving the page keeps it, and auto takes it out again.
        s.run("page.save", &p(&[("path", "work/new-section-1/untitled-page"), ("body", "مرحبا")])).expect("save");
        assert_eq!(text_of(s.run("page.direction", &page).expect("read")), "rtl", "a save must not lose it");
        s.run("page.direction", &p(&[("path", "work/new-section-1/untitled-page"), ("dir", "auto")])).expect("auto");
        assert_eq!(text_of(s.run("page.direction", &page).expect("read")), "auto");
        assert!(s.run("page.direction", &p(&[("path", "work/new-section-1/untitled-page"), ("dir", "sideways")])).is_err());
    }

    /// A page can be locked read only and unlocked again. The lock is the page's own, so the
    /// command reports it and the page's words are not touched.
    #[test]
    fn a_page_can_be_locked_read_only_and_unlocked() {
        let t = TempDir::new("engine-read-only");
        let mut s = session(&t);
        s.run("notebook.create", &p(&[("name", "Work"), ("format", "cmgfm")])).expect("notebook");
        let path = "work/new-section-1/untitled-page";
        let page = p(&[("path", path)]);
        assert_eq!(text_of(s.run("page.read_only", &page).expect("read")), "false", "a new page is editable");

        s.run("page.read_only", &p(&[("path", path), ("locked", "true")])).expect("lock");
        assert_eq!(text_of(s.run("page.read_only", &page).expect("read")), "true");
        assert!(
            s.run(
                "page.save",
                &p(&[
                    ("path", path),
                    (
                        "body", "words
"
                    )
                ])
            )
            .is_err(),
            "a locked page refuses a save"
        );
        assert_eq!(text_of(s.run("page.read_only", &page).expect("read")), "true", "the refused save keeps the lock");

        s.run("page.read_only", &p(&[("path", path), ("locked", "false")])).expect("unlock");
        assert_eq!(text_of(s.run("page.read_only", &page).expect("read")), "false");
        assert!(s.run("page.read_only", &p(&[("path", path), ("locked", "maybe")])).is_err());
    }

    /// Justification is told to the page by the paragraph's place among its blocks, and the
    /// page's words are not touched by it.
    #[test]
    fn a_page_can_be_told_which_paragraphs_are_justified() {
        let t = TempDir::new("engine-justify");
        let mut s = session(&t);
        s.run("notebook.create", &p(&[("name", "Work"), ("format", "cmgfm")])).expect("notebook");
        let path = "work/new-section-1/untitled-page";
        let page = p(&[("path", path)]);
        assert_eq!(text_of(s.run("page.justify", &page).expect("read")), "", "nothing is justified until it is asked for");

        let body = "واحد\n\nاثنان\n\nثلاثة\n";
        s.run("page.save", &p(&[("path", path), ("body", body)])).expect("save");
        s.run("page.justify", &p(&[("path", path), ("blocks", "1")])).expect("set");
        assert_eq!(text_of(s.run("page.justify", &page).expect("read")), "1");

        // A strength rides with the block number, and a number on its own is the middle one.
        s.run("page.justify", &p(&[("path", path), ("blocks", "1:high, 2")])).expect("set");
        assert_eq!(text_of(s.run("page.justify", &page).expect("read")), "1:high, 2");
        s.run("page.justify", &p(&[("path", path), ("blocks", "1")])).expect("set");

        // It is in the file, so it travels with the folder, and the words are as they were.
        let file = s.resolve(path).expect("path").join("index.md");
        assert!(std::fs::read_to_string(&file).expect("read").contains("justify: 1"));
        match s.run("page.load", &page).expect("load") {
            Output::Page(loaded) => assert_eq!(loaded.body.trim_end(), body.trim_end(), "no tatweel is written into the page"),
            other => panic!("expected a page, got {other:?}"),
        }

        // Saving the page keeps it; an empty list draws every paragraph ragged again.
        s.run("page.save", &p(&[("path", path), ("body", body)])).expect("save");
        assert_eq!(text_of(s.run("page.justify", &page).expect("read")), "1", "a save must not lose it");
        assert_eq!(text_of(s.run("page.justify", &p(&[("path", path), ("blocks", "")])).expect("clear")), "");
        assert!(s.run("page.justify", &p(&[("path", path), ("blocks", "sideways")])).is_err());
    }

    /// An HTML page keeps it too, in a meta tag.
    #[test]
    fn an_html_page_keeps_its_direction_in_a_meta_tag() {
        let t = TempDir::new("engine-dir-html");
        let mut s = session(&t);
        s.run("notebook.create", &p(&[("name", "Work"), ("format", "html")])).expect("notebook");
        let path = "work/new-section-1/untitled-page";
        s.run("page.direction", &p(&[("path", path), ("dir", "rtl")])).expect("set");
        s.run("page.save", &p(&[("path", path), ("body", "<p>مرحبا</p>")])).expect("save");
        assert_eq!(text_of(s.run("page.direction", &p(&[("path", path)])).expect("read")), "rtl");
        let loaded = s.run("page.load", &p(&[("path", path)])).expect("load");
        match loaded {
            Output::Page(page) => assert_eq!(page.dir, Some(Dir::Rtl)),
            other => panic!("expected a page, got {other:?}"),
        }
    }

    #[test]
    fn full_workflow_through_commands_only() {
        let t = TempDir::new("eng1");
        let mut s = session(&t);
        let nb = path_of(s.run("notebook.create", &p(&[("name", "Work"), ("empty", "true")])).expect("nb"));
        let sec = path_of(
            s.run("node.create", &p(&[("parent", nb.to_str().expect("utf8")), ("kind", "section"), ("title", "Projects"), ("format", "cmgfm")]))
                .expect("sec"),
        );
        let page = path_of(s.run("node.create", &p(&[("parent", sec.to_str().expect("utf8")), ("kind", "page"), ("title", "Plan")])).expect("page"));
        assert!(page.join("index.md").is_file(), "the section's format applies");
        let sub = path_of(
            s.run("node.create", &p(&[("parent", page.to_str().expect("utf8")), ("kind", "page"), ("title", "Sub"), ("format", "html")]))
                .expect("sub"),
        );
        assert!(sub.join("index.html").is_file(), "an explicit format wins");
        assert_eq!(s.tree().len(), 1);
        assert_eq!(s.tree()[0].count(), 4);
        s.run("page.save", &p(&[("path", page.to_str().expect("utf8")), ("body", "# Plan\n\nship it\n")])).expect("save");
        match s.run("page.load", &p(&[("path", page.to_str().expect("utf8"))])).expect("load") {
            Output::Page(pg) => assert_eq!(pg.body, "# Plan\n\nship it\n"),
            other => panic!("{other:?}"),
        }
        match s.run("search.query", &p(&[("q", "ship")])).expect("search") {
            Output::Hits(h) => assert_eq!(h.len(), 1),
            other => panic!("{other:?}"),
        }
        s.run("node.title", &p(&[("path", page.to_str().expect("utf8")), ("title", "Plan v2")])).expect("title");
        assert_eq!(s.tree()[0].children[0].children[0].info.title, "Plan v2");
        match s.run("node.delete", &p(&[("path", page.to_str().expect("utf8"))])).expect("delete") {
            Output::Count(n) => assert_eq!(n, 2),
            other => panic!("{other:?}"),
        }
        assert_eq!(s.tree()[0].count(), 2);
    }

    #[test]
    fn relative_paths_resolve_from_the_notebooks_folder() {
        let t = TempDir::new("eng2");
        let mut s = session(&t);
        s.run("notebook.create", &p(&[("name", "Work")])).expect("nb");
        s.run("node.create", &p(&[("parent", "work"), ("kind", "page"), ("title", "P")])).expect("page by relative path");
    }

    #[test]
    fn paths_outside_the_notebooks_folder_are_refused() {
        let t = TempDir::new("eng3");
        let mut s = session(&t);
        s.run("notebook.create", &p(&[("name", "Work")])).expect("nb");
        std::fs::create_dir_all(t.path().join("elsewhere")).expect("dir");
        for bad in [t.path().to_str().expect("utf8"), "..", "../elsewhere", "work/../../elsewhere"] {
            assert!(s.run("node.delete", &p(&[("path", bad)])).is_err(), "{bad}");
            assert!(s.run("node.create", &p(&[("parent", bad), ("kind", "page"), ("title", "x")])).is_err(), "{bad}");
        }
        assert!(t.path().join("elsewhere").exists());
    }

    #[test]
    fn missing_and_bad_parameters_are_errors_not_panics() {
        let t = TempDir::new("eng4");
        let mut s = session(&t);
        assert!(matches!(s.run("notebook.create", &p(&[])), Err(EngineError::MissingParam("name"))));
        assert!(matches!(s.run("no.such.command", &p(&[])), Err(EngineError::UnknownCommand(_))));
        assert!(s.run("notebook.create", &p(&[("name", "x"), ("format", "docx")])).is_err());
        assert!(s.run("search.query", &p(&[("q", "x"), ("limit", "many")])).is_err());
        assert!(s.run("settings.default_format.set", &p(&[("format", "pdf")])).is_err());
    }

    #[test]
    fn settings_commands() {
        let t = TempDir::new("eng5");
        let mut s = session(&t);
        s.run("settings.default_format.set", &p(&[("format", "markdown")])).expect("set");
        match s.run("settings.default_format.get", &p(&[])).expect("get") {
            Output::Text(m) => assert!(m.starts_with("cmgfm"), "{m}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn attaching_a_file_and_bytes() {
        let t = TempDir::new("eng6");
        let mut s = session(&t);
        let nb = path_of(s.run("notebook.create", &p(&[("name", "N")])).expect("nb"));
        let page = path_of(s.run("node.create", &p(&[("parent", nb.to_str().expect("utf8")), ("kind", "page"), ("title", "P")])).expect("page"));
        let src = t.path().join("clip.mp4");
        std::fs::write(&src, b"v").expect("src");
        match s
            .run_with_origin(
                "page.attach",
                &p(&[("path", page.to_str().expect("utf8")), ("source", src.to_str().expect("utf8"))]),
                crate::InvocationOrigin::LocalUi,
            )
            .expect("attach")
        {
            Output::Text(link) => assert_eq!(link, "assets/clip.mp4"),
            other => panic!("{other:?}"),
        }
        assert_eq!(s.attach_bytes(page.to_str().expect("utf8"), "pic.png", b"png").expect("bytes"), "assets/pic.png");
    }

    #[test]
    fn check_command_reports() {
        let t = TempDir::new("eng7");
        let mut s = session(&t);
        let nb = path_of(s.run("notebook.create", &p(&[("name", "N")])).expect("nb"));
        match s.run("notebook.check", &p(&[("path", nb.to_str().expect("utf8"))])).expect("check") {
            Output::Report(r) => assert!(r.problems.is_empty() && r.nodes == 3, "the notebook with its first section and page: {r:?}"),
            other => panic!("{other:?}"),
        }
    }

    /// Issue #730: a folder inside the notebooks folder but not the notebooks folder itself
    /// (`notebooks/Archive`) is "another folder" too. The notebooks folder lists only the
    /// notebooks directly in it, so the new notebook is opened from where it is: it shows, it
    /// is still open after a restart, and it can be closed again.
    #[test]
    fn a_notebook_created_in_a_subfolder_of_the_notebooks_folder_stays_open() {
        let t = TempDir::new("engine-cloud-nested");
        let mut s = session(&t);
        let archive = s.root().join("Archive");
        std::fs::create_dir_all(&archive).expect("archive folder");
        let arg = archive.to_string_lossy().to_string();
        let nb = path_of(
            s.run_with_origin("notebook.create", &p(&[("name", "Old trips"), ("folder", &arg)]), crate::InvocationOrigin::LocalUi).expect("notebook"),
        );
        assert!(s.tree().iter().any(|n| n.path == nb), "the new notebook shows");

        let mut again = session(&t);
        assert!(again.tree().iter().any(|n| n.path == nb), "it is still open after a restart");
        let nb_arg = nb.to_string_lossy().to_string();
        again.run_with_origin("notebook.close", &p(&[("path", &nb_arg)]), crate::InvocationOrigin::LocalUi).expect("close");
        assert!(!again.tree().iter().any(|n| n.path == nb), "it can be closed");
        assert!(!session(&t).tree().iter().any(|n| n.path == nb), "and stays closed");
        assert!(nb.join("new-section-1").is_dir(), "closing deletes nothing");
    }

    /// A notebook opened from a subfolder, after the notebooks folder moved to that subfolder,
    /// is now listed by the notebooks folder itself; closing it closes it, and it stays closed.
    #[test]
    fn a_notebook_opened_elsewhere_closes_after_the_notebooks_folder_moves_to_it() {
        let t = TempDir::new("engine-nested-close");
        let mut s = session(&t);
        let archive = s.root().join("Archive");
        std::fs::create_dir_all(&archive).expect("archive folder");
        let arg = archive.to_string_lossy().to_string();
        let nb = path_of(
            s.run_with_origin("notebook.create", &p(&[("name", "Book"), ("folder", &arg)]), crate::InvocationOrigin::LocalUi).expect("notebook"),
        );
        s.set_root(&archive).expect("move the notebooks folder");
        assert!(s.close_notebook(&nb), "closed");
        assert!(!s.tree().iter().any(|n| n.path == nb), "not shown once closed");
        assert!(!session(&t).opened_elsewhere().contains(&nb), "no longer remembered as opened elsewhere");
    }

    /// A link in the notebooks folder to a notebook deeper inside it already lists that
    /// notebook; opening a page through the link does not list it a second time.
    #[test]
    fn a_notebook_listed_through_a_link_is_listed_once() {
        let t = TempDir::new("engine-nested-link");
        let mut s = session(&t);
        let archive = s.root().join("Archive");
        std::fs::create_dir_all(&archive).expect("archive folder");
        let arg = archive.to_string_lossy().to_string();
        let nb = path_of(
            s.run_with_origin("notebook.create", &p(&[("name", "Book"), ("folder", &arg)]), crate::InvocationOrigin::LocalUi).expect("notebook"),
        );
        assert!(s.close_notebook(&nb), "put away, so only the link lists it");
        let link = s.root().join("link");
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(&nb, &link);
        // A symbolic link needs a privilege on Windows; a junction, the other folder link, does not.
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_dir(&nb, &link).or_else(|_| {
            let status = std::process::Command::new("cmd").arg("/C").arg("mklink").arg("/J").arg(&link).arg(&nb).output()?.status;
            if status.success() { Ok(()) } else { Err(std::io::Error::other("mklink /J failed")) }
        });
        if made.is_err() {
            eprintln!("skipped: this machine does not allow folder links");
            return;
        }
        s.refresh();
        let page = s.page_to_show("link").expect("a page through the link");
        assert!(page.is_dir());
        let canon = std::fs::canonicalize(&nb).expect("canonical");
        let listed = s.tree().iter().filter(|n| std::fs::canonicalize(&n.path).is_ok_and(|c| c == canon)).count();
        assert_eq!(listed, 1, "{:?}", s.tree().iter().map(|n| &n.path).collect::<Vec<_>>());

        // Opened by its real path or through the link, the notebook is the one the tree lists,
        // so the window finds its pages by the path it is given back.
        for path in [nb.clone(), link.clone()] {
            let arg = path.to_string_lossy().to_string();
            let opened = path_of(s.run_with_origin("notebook.open", &p(&[("path", &arg)]), crate::InvocationOrigin::LocalUi).expect("open"));
            assert!(s.tree().iter().any(|n| n.path == opened), "{opened:?} is in the tree");
            assert_eq!(s.tree().iter().filter(|n| std::fs::canonicalize(&n.path).is_ok_and(|c| c == canon)).count(), 1);
        }
    }

    /// Issue #730: a notebook made in another folder, such as a cloud folder, is made there and
    /// opened from there; a folder that is not there is refused and nothing is made.
    #[test]
    fn a_notebook_can_be_created_in_another_folder() {
        let t = TempDir::new("engine-cloud-create");
        let mut s = session(&t);
        let cloud = t.path().join("Dropbox");
        std::fs::create_dir_all(&cloud).expect("cloud folder");
        let cloud_arg = cloud.to_string_lossy().to_string();
        let nb = path_of(
            s.run_with_origin("notebook.create", &p(&[("name", "Shared"), ("folder", &cloud_arg)]), crate::InvocationOrigin::LocalUi)
                .expect("notebook"),
        );
        let canon = std::fs::canonicalize(&cloud).expect("canon");
        assert!(nb.starts_with(&canon), "{nb:?} is in {canon:?}");
        assert!(nb.join("new-section-1").join("untitled-page").is_dir());
        assert!(s.tree().iter().any(|n| n.path == nb), "the new notebook is open");
        assert!(!s.root().join("shared").exists(), "nothing is made in the notebooks folder");

        let missing = t.path().join("Nope").to_string_lossy().to_string();
        assert!(matches!(s.run("notebook.create", &p(&[("name", "X"), ("folder", &missing)])), Err(EngineError::BadParam(_))));
        assert!(matches!(s.run("notebook.create", &p(&[("name", "X"), ("folder", "relative/path")])), Err(EngineError::BadParam(_))));
        assert!(!t.path().join("Nope").exists());
    }

    /// Issue #730: listing the cloud folders works on any machine, with or without any.
    #[test]
    fn cloud_folders_lists_tab_separated_lines() {
        let t = TempDir::new("engine-cloud-list");
        let mut s = session(&t);
        let text = text_of(s.run_with_origin("cloud.folders", &Params::new(), crate::InvocationOrigin::LocalUi).expect("cloud folders"));
        for line in text.lines() {
            let fields: Vec<&str> = line.split('\t').collect();
            assert_eq!(fields.len(), 4, "{line}");
            assert!(notecraft_store::cloud::Provider::parse(fields[0]).is_some(), "{line}");
        }
    }

    /// Every command, with junk parameters, must return a result and never panic or
    /// touch anything outside the notebooks folder.
    #[test]
    fn hostile_params_never_panic() {
        let t = TempDir::new("eng8");
        let mut s = session(&t);
        let nb = path_of(s.run("notebook.create", &p(&[("name", "Work")])).expect("nb"));
        let outside = t.path().join("outside.txt");
        std::fs::write(&outside, "keep").expect("outside");
        let long = "x".repeat(10_000);
        let junk: Vec<String> = vec![
            String::new(),
            " ".into(),
            "\u{0}".into(),
            "..".into(),
            "../..".into(),
            "C:\\Windows".into(),
            "/etc".into(),
            "a/b/c".into(),
            "\u{1F600}\u{e9}\u{4e2d}".into(),
            "page".into(),
            "section".into(),
            "html".into(),
            "-1".into(),
            "99999999999999999999".into(),
            nb.to_string_lossy().into_owned(),
            outside.to_string_lossy().into_owned(),
            long,
        ];
        let keys = ["name", "parent", "kind", "title", "format", "path", "body", "source", "q", "limit"];
        for spec in registry() {
            for value in &junk {
                let mut params = Params::new();
                for k in keys {
                    params.insert(k.to_string(), value.clone());
                }
                if spec.id == "node.delete" && value == &nb.to_string_lossy() {
                    continue; // a legitimate delete of the notebook; covered elsewhere
                }
                let r = s.run(spec.id, &params);
                assert!(!matches!(r, Err(EngineError::Panicked(_))), "{} panicked with {value:?}", spec.id);
            }
        }
        assert_eq!(std::fs::read_to_string(&outside).expect("outside"), "keep");
    }

    /// Issue #550: spoken words are searched only once the setting is on, and a recording with no
    /// timed transcript is reported.
    #[test]
    fn spoken_words_are_searched_once_audio_search_is_on() {
        let t = TempDir::new("engine-spoken");
        let settings = Settings::at(t.path().join("settings").join("s.toml"));
        let mut s = Session::new(&t.path().join("notebooks"), settings.clone()).expect("session");
        let book = path_of(s.run("notebook.create", &p(&[("name", "Book")])).expect("notebook"));
        let section =
            path_of(s.run("node.create", &p(&[("parent", &book.to_string_lossy()), ("kind", "section"), ("title", "Talks")])).expect("section"));
        let page =
            path_of(s.run("node.create", &p(&[("parent", &section.to_string_lossy()), ("kind", "page"), ("title", "Kickoff")])).expect("page"));
        std::fs::create_dir_all(page.join("assets")).expect("assets");
        std::fs::write(page.join("assets").join("Talk.wav"), b"RIFF").expect("audio");
        std::fs::write(page.join("assets").join("Other.mp3"), b"ID3").expect("audio");
        let body = "<p><a href=\"assets/Talk.wav\">Talk.wav</a></p><p>[00:02:03.400 - 00:02:07.000] Ship the importer next</p>";
        s.run("page.save", &p(&[("path", &page.to_string_lossy()), ("body", body)])).expect("save");
        assert!(s.run("search.spoken", &p(&[("q", "importer")])).is_err(), "off until it is turned on");
        settings.set(notecraft_store::spoken::SETTING, "true").expect("setting");
        let Output::Spoken(found) = s.run("search.spoken", &p(&[("q", "importer")])).expect("search") else { panic!("spoken") };
        assert_eq!(found.clips.len(), 1);
        assert_eq!((found.clips[0].recording.as_str(), found.clips[0].start_ms), ("assets/Talk.wav", 123_400));
        assert_eq!(found.unindexed.iter().map(|u| u.recording.as_str()).collect::<Vec<_>>(), ["assets/Other.mp3"]);
        let json = crate::output_json(&Output::Spoken(found));
        assert_eq!(json["clips"][0]["start"], "00:02:03");
    }
}
