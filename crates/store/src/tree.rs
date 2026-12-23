//! Reading the notebook tree from folders.

use crate::parallel;
use notecraft_formats::{frontmatter, html};
use notecraft_model::{NodeColor, NodeKind, PageFormat, kv};
use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// What a folder says about itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeInfo {
    pub kind: NodeKind,
    pub title: String,
    /// The colour the user gave this notebook, group or section. Pages have none.
    pub color: Option<NodeColor>,
    /// For a page, the format of its content file. For a notebook, section group or
    /// section, the default format it sets for new pages below it, if any.
    pub format: Option<PageFormat>,
    pub id: String,
    pub order: u32,
    /// For a page, whether it is locked read only, as its own head says (issue #441). Always
    /// false for a notebook, group or section.
    pub read_only: bool,
    /// For a page, when it last changed, as its own head says (`updated`).
    pub updated: Option<String>,
    /// For a section with a password, whether it is locked or open (issue #523). `None` for
    /// everything else.
    pub protected: Option<crate::protect::State>,
    /// For a page, whether its content file is there but could not be read as text, so
    /// nothing in its head (title, id, order) is known. The title then names the folder
    /// and says so, and the order sorts the page last. Reordering skips such a page
    /// rather than failing part way through its siblings. Always false for a notebook,
    /// group or section.
    pub unreadable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub path: PathBuf,
    pub info: NodeInfo,
    pub children: Vec<Node>,
}

impl Node {
    /// This node and everything below it.
    pub fn count(&self) -> usize {
        1 + self.children.iter().map(Node::count).sum::<usize>()
    }

    /// Paths of every node that has children, at every depth.
    pub fn branches(&self, out: &mut Vec<PathBuf>) {
        if !self.children.is_empty() {
            out.push(self.path.clone());
            for c in &self.children {
                c.branches(out);
            }
        }
    }

    pub fn depth(&self) -> usize {
        1 + self.children.iter().map(Node::depth).max().unwrap_or(0)
    }
}

/// A path for people: without the `\\?\` prefix Windows adds to resolved paths.
/// A verbatim network share `\\?\UNC\server\share` is `\\server\share`, not `UNC\server\share`.
pub fn display_path(p: &Path) -> String {
    let s = p.to_string_lossy();
    if let Some(share) = s.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{share}");
    }
    s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
}

pub fn folder_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// What an untitled page is called in the tree, the page list and the window's title bar.
/// Never written into a page's own file as real content: a page with no title of its own
/// has nothing in its head that says so, and this is only ever the fallback shown for it.
/// A page carrying a `title` key is never untitled, however short or plain that title is.
pub const UNTITLED_PAGE: &str = "Untitled page";

/// The title written in a page's own file, with no fallback: `None` when there is no
/// title key at all, or the key is there but empty once trimmed. Shared by `read_node`,
/// which falls back to [`UNTITLED_PAGE`] for display, and by `page::load_page`, which
/// needs to tell a real title from the fallback so the title area can be drawn blank.
pub(crate) fn raw_title(format: PageFormat, text: &str) -> Option<String> {
    let title = match format {
        PageFormat::Html => html::title(html::head(text)),
        PageFormat::Cmgfm => frontmatter::value(&frontmatter::split_front(text).0, "title"),
    };
    title.filter(|t| !t.trim().is_empty())
}

/// The content file of a page. If a folder has both `index.html` and `index.md`
/// (which `check` reports), HTML wins.
pub fn page_file(dir: &Path) -> Option<(PageFormat, PathBuf)> {
    PageFormat::ALL.iter().map(|f| (*f, dir.join(f.file_name()))).find(|(_, p)| p.is_file())
}

pub fn read_node(dir: &Path) -> Option<NodeInfo> {
    if let Some((format, file)) = page_file(dir) {
        let Some(text) = page_head(format, &file) else {
            // The page is there but its head cannot be read (not UTF-8, or no
            // permission). Listing it as an untitled page with order 0 would hide
            // that and break a reorder of its siblings part way through, so it is
            // marked instead and sorts last.
            log::warn!("page not readable: {} could not be read", file.display());
            let folder = folder_name(dir);
            return Some(NodeInfo {
                kind: NodeKind::Page,
                title: if folder.is_empty() { "Unreadable page".to_string() } else { format!("{folder} (unreadable)") },
                color: None,
                format: Some(format),
                id: String::new(),
                order: u32::MAX,
                read_only: false,
                updated: None,
                protected: None,
                unreadable: true,
            });
        };
        let (front, _) = match format {
            PageFormat::Html => Default::default(),
            PageFormat::Cmgfm => frontmatter::split_front(&text),
        };
        let value = |key: &str| match format {
            PageFormat::Html => html::meta(&text, &format!("notecraft:{key}")),
            PageFormat::Cmgfm => frontmatter::value(&front, key),
        };
        // A page with no title of its own is called "Untitled page" here, not by the
        // folder's slug: the owner asked for a page with nothing typed yet to read as
        // untitled, the same way it does in OneNote, rather than show the name the folder
        // happened to be given at creation.
        return Some(NodeInfo {
            kind: NodeKind::Page,
            title: raw_title(format, &text).unwrap_or_else(|| UNTITLED_PAGE.to_string()),
            color: None,
            format: Some(format),
            id: value("id").unwrap_or_default(),
            order: value("order").and_then(|v| v.parse().ok()).unwrap_or(0),
            read_only: crate::page::read_only_in(format, &text),
            updated: value("updated").map(|v| v.trim().to_string()).filter(|v| !v.is_empty()),
            protected: None,
            unreadable: false,
        });
    }
    let text = fs::read_to_string(dir.join("_node.toml")).ok()?;
    let map = kv::parse(&text);
    Some(NodeInfo {
        kind: map.get("kind").and_then(|k| NodeKind::parse(k)).unwrap_or(NodeKind::Section),
        title: map.get("title").cloned().unwrap_or_else(|| folder_name(dir)),
        color: map.get("color").and_then(|c| NodeColor::parse(c)),
        format: map.get("format").and_then(|f| PageFormat::parse(f).ok()),
        id: map.get("id").cloned().unwrap_or_default(),
        order: map.get("order").and_then(|v| v.parse().ok()).unwrap_or(0),
        read_only: false,
        updated: None,
        protected: crate::protect::state_in(dir, &map),
        unreadable: false,
    })
}

/// The start of a page's file, up to the end of its head: all that the tree shows of a page is
/// there, and a page can be megabytes long. `None` when the file cannot be read or its head is
/// not text.
fn page_head(format: PageFormat, file: &Path) -> Option<String> {
    use std::io::Read;
    const FIRST: usize = 4 * 1024;
    let mut open = fs::File::open(file).ok()?;
    let (mut bytes, mut want) = (Vec::with_capacity(FIRST), FIRST);
    loop {
        let got = open.by_ref().take(want as u64).read_to_end(&mut bytes).ok()?;
        let end = match format {
            PageFormat::Html => html::head_end(&bytes),
            PageFormat::Cmgfm => frontmatter::front_end(&bytes),
        };
        if end.is_some() || got < want {
            bytes.truncate(end.unwrap_or(bytes.len()));
            return String::from_utf8(bytes).ok();
        }
        want = bytes.len();
    }
}

/// Child folders in display order: by `order`, then by name. Skips `assets` and
/// folders whose names start with a dot.
pub fn child_dirs(dir: &Path) -> Vec<PathBuf> {
    listed(dir, &Seen::default()).into_iter().map(|(path, _)| path).collect()
}

/// The nodes directly in `dir` in display order, each with what it says about itself. Each is read
/// once: use this rather than [`child_dirs`] and [`read_node`].
pub fn children(dir: &Path) -> Vec<(PathBuf, NodeInfo)> {
    listed(dir, &Seen::default()).into_iter().filter_map(|(path, info)| Some((path, info?))).collect()
}

/// Whether a folder of this name can be a node.
fn is_node_name(name: &str) -> bool {
    name != "assets" && !name.starts_with('.')
}

/// The child folders of `dir` in display order, with `None` for one that has no node file.
fn listed(dir: &Path, seen: &Seen) -> Vec<(PathBuf, Option<NodeInfo>)> {
    let entry = |e: fs::DirEntry| {
        let path = e.path();
        if e.file_type().is_ok_and(|t| t.is_symlink()) && is_node_name(&folder_name(&path)) {
            seen.link(&path);
        }
        path
    };
    let Ok(paths) = whole_listing(|| fs::read_dir(dir).map(|rd| rd.filter_map(|e| e.ok()).map(entry).collect())) else {
        return Vec::new();
    };
    let named = paths.into_iter().map(|p| (folder_name(&p), p)).filter(|(n, _)| is_node_name(n));
    let named: Vec<(String, PathBuf)> = named.collect();
    let read = |(n, p): (String, PathBuf)| {
        fs::metadata(&p).is_ok_and(|m| m.is_dir()).then(|| {
            let info = read_node(&p);
            (info.as_ref().map_or(0, |i| i.order), n, p, info)
        })
    };
    let mut found: Vec<(u32, String, PathBuf, Option<NodeInfo>)> = parallel::map(named, 16, read).into_iter().flatten().collect();
    found.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    found.into_iter().map(|(_, _, path, info)| (path, info)).collect()
}

/// A folder's entries, each once. A synced folder's mount (onedriver, for OneDrive) now and then
/// hands back a listing with one entry in it twice and another missing, about one listing in seven
/// hundred while a notebook is open. Taken as it came, a page or section showed twice in the pane
/// and its neighbour was gone until the next refresh. A listing that names something twice is
/// therefore read again, a few times; should every read be torn, or a read again fail, the last torn
/// one is used with each entry once.
pub(crate) fn whole_listing(mut read: impl FnMut() -> std::io::Result<Vec<PathBuf>>) -> std::io::Result<Vec<PathBuf>> {
    const TRIES: usize = 5;
    let mut last = Vec::new();
    for tried in 0..TRIES {
        // Once a read has come back torn, a read that then fails keeps what that one had rather
        // than losing the folder's every entry.
        let got = match read() {
            Ok(got) => got,
            Err(e) if tried == 0 => return Err(e),
            Err(e) => {
                log::warn!("a folder listing named an entry twice and could not be read again: {e}");
                break;
            }
        };
        let mut seen = std::collections::HashSet::with_capacity(got.len());
        if got.iter().all(|p| seen.insert(p)) {
            return Ok(got);
        }
        last = got;
        if tried + 1 == TRIES {
            log::warn!("a folder listing named an entry twice {TRIES} times running; each is used once");
        }
    }
    last.sort();
    last.dedup();
    Ok(last)
}

/// How deep the tree walk goes. Real notebooks nest pages a handful of levels; the cap
/// is a backstop so a folder layout that links back into itself, or nests without end,
/// cannot recurse until the process aborts. It matches the export walk's cap.
const MAX_DEPTH: usize = 64;

pub fn load_tree(dir: &Path) -> Option<Node> {
    load_node(dir.to_path_buf(), read_node(dir), &Seen::default(), &[], 0)
}

/// The node at `path`, already read, with everything below it. A folder linked into a notebook
/// is followed, as before; only a link that loops back to a folder above it is cut, so a linked
/// section elsewhere still loads. Ancestors are compared by canonical path, which resolves
/// links and junctions alike.
fn load_node(path: PathBuf, info: Option<NodeInfo>, seen: &Seen, ancestors: &[PathBuf], depth: usize) -> Option<Node> {
    if depth > MAX_DEPTH {
        log::warn!("folder not listed: {} is nested more than {MAX_DEPTH} levels deep", path.display());
        return None;
    }
    let real = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
    if ancestors.contains(&real) {
        log::warn!("folder not listed: {} links back to a folder above it", path.display());
        return None;
    }
    let Some(info) = info else {
        // A folder with no node file is not listed. Say so, so that a folder which should show does not vanish silently.
        log::warn!("folder not listed: {} has no node file", path.display());
        return None;
    };
    let mut below = ancestors.to_vec();
    below.push(real);
    let children = parallel::map(listed(&path, seen), 8, |(child, info)| load_node(child, info, seen, &below, depth + 1))
        .into_iter()
        .flatten()
        .collect();
    Some(Node { path, info, children })
}

/// Every notebook directly inside `root`.
pub fn load_notebooks(root: &Path) -> Vec<Node> {
    let links = &mut Links::default();
    load_all(notebooks_in(root, links), Vec::new(), links)
}

/// The notebooks directly inside `root` in display order, each with what it says about itself.
pub fn notebooks_in(root: &Path, links: &mut Links) -> Vec<(PathBuf, NodeInfo)> {
    let seen = Seen::default();
    let found = listed(root, &seen);
    links.learn(seen);
    found.into_iter().filter_map(|(path, info)| Some((path, info.filter(|i| i.kind == NodeKind::Notebook)?))).collect()
}

/// The nodes named, already read, each with everything below it. One of `kept` is used as it is
/// for what is below it, and is not read again.
pub fn load_all(nodes: Vec<(PathBuf, NodeInfo)>, kept: Vec<Node>, links: &mut Links) -> Vec<Node> {
    let seen = Seen::default();
    let loaded = with_known(nodes.into_iter().map(|(path, info)| (path, Some(info))).collect(), kept, &seen);
    links.learn(seen);
    loaded
}

/// The nodes named, in that order: one that is `known` with what it says now and the children it
/// is known to have, and the others read whole.
fn with_known(nodes: Vec<(PathBuf, Option<NodeInfo>)>, known: Vec<Node>, seen: &Seen) -> Vec<Node> {
    let mut known: HashMap<PathBuf, Node> = known.into_iter().map(|n| (n.path.clone(), n)).collect();
    let paired: Vec<_> = nodes.into_iter().map(|(path, info)| (known.remove(&path), path, info)).collect();
    // What is not there any more leaves its links behind.
    known.into_keys().for_each(|gone| seen.left(gone));
    // Another node in the same place, and a section locked or unlocked since, have other children.
    let node = |(known, path, info): (Option<Node>, PathBuf, Option<NodeInfo>)| match (known, info) {
        (Some(known), Some(info)) if same_folder(&known.info, &info) => Some(Node { info, ..known }),
        (known, info) => {
            if known.is_some() {
                seen.left(path.clone());
            }
            load_node(path, info, seen, &[], 0)
        }
    };
    parallel::map(paired, 8, node).into_iter().flatten().collect()
}

/// Whether what is known to be in a node is still what is in it, going by what the node says now.
fn same_folder(known: &NodeInfo, now: &NodeInfo) -> bool {
    (&known.id, known.kind, known.protected) == (&now.id, now.kind, now.protected)
}

/// The links to folders met while a tree was read, and where each leads. A folder shown through a
/// link has another path in the tree than its own, and may show in several places.
#[derive(Clone, Debug, Default)]
pub struct Links {
    /// Each link's path in the tree, and the folder it leads to.
    known: Vec<(PathBuf, PathBuf)>,
    /// Whether some link leads nowhere now: what would bring its folder back cannot be told.
    broken: bool,
}

impl Links {
    /// Every path in the tree that shows the folder `real` (a path without links), or something
    /// below it. `None` when that cannot be told.
    pub fn places(&self, real: &Path) -> Option<Vec<PathBuf>> {
        if self.broken {
            return None;
        }
        let through = self.known.iter().filter_map(|(link, target)| match real.strip_prefix(target) {
            // Joining an empty path would add a separator.
            Ok(rest) if rest.as_os_str().is_empty() => Some(link.clone()),
            Ok(rest) => Some(link.join(rest)),
            Err(_) => target.starts_with(real).then(|| link.clone()),
        });
        Some(std::iter::once(real.to_path_buf()).chain(through).collect())
    }

    /// Notes that the tree shows `path`, if it is a link or is reached through one.
    pub fn note(&mut self, path: &Path) {
        self.known.retain(|(link, _)| link != path);
        match fs::canonicalize(path) {
            Ok(real) if real == path || !real.is_dir() => {}
            Ok(real) => self.known.push((path.to_path_buf(), real)),
            Err(_) => self.broken = true,
        }
    }

    /// Keeps only the links whose path `keep` says yes to.
    pub fn retain(&mut self, keep: impl Fn(&Path) -> bool) {
        self.known.retain(|(link, _)| keep(link));
    }

    fn learn(&mut self, seen: Seen) {
        let left = seen.left.into_inner().unwrap_or_default();
        if !self.known.is_empty() && !left.is_empty() {
            self.known.retain(|(link, _)| !left.iter().any(|dir| link.starts_with(dir)));
        }
        for link in seen.links.into_inner().unwrap_or_default() {
            self.note(&link);
        }
    }
}

/// What reading part of a tree found besides its nodes. Shared by the threads that read it.
#[derive(Default)]
struct Seen {
    links: Mutex<Vec<PathBuf>>,
    /// Folders whose nodes were let go: the links known below them are forgotten.
    left: Mutex<Vec<PathBuf>>,
    unsure: AtomicBool,
}

impl Seen {
    fn link(&self, path: &Path) {
        if let Ok(mut links) = self.links.lock() {
            links.push(path.to_path_buf());
        }
    }

    fn left(&self, path: PathBuf) {
        if let Ok(mut left) = self.left.lock() {
            left.push(path);
        }
    }

    /// Notes `path` if it is a link, for a path that did not come from a listing.
    fn look(&self, path: &Path) {
        if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
            self.link(path);
        }
    }
}

/// How much of a node to read again. Each is more than the one before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reread {
    /// What it says about itself.
    Itself,
    /// That, which nodes are directly in it, and what each of them says about itself.
    Children,
    /// That, and everything below it.
    Below,
}

/// What came of reading part of a notebook again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// The notebook itself is not there any more.
    Gone,
    /// Two names differ only in their letters' case, which on some disks are one folder: the
    /// notebooks are to be loaded again.
    Unsure,
}

/// The places to read again below a node, by folder name.
#[derive(Default)]
struct Wanted {
    how: Option<Reread>,
    inside: HashMap<OsString, Wanted>,
}

/// Reads the `places` that are in `notebook` again, leaving the rest of it as it is. The result is
/// what [`load_tree`] would give, as long as nothing else in it changed on disk. A place that is
/// not known yet is added, one that is gone is taken away, and the nodes beside it are put in order.
pub fn reread(notebook: &mut Node, places: &[(PathBuf, Reread)], links: &mut Links) -> Outcome {
    let mut wanted = Wanted::default();
    for (place, how) in places {
        let Ok(rest) = place.strip_prefix(&notebook.path) else { continue };
        let at = rest.components().fold(&mut wanted, |at, part| at.inside.entry(part.as_os_str().to_os_string()).or_default());
        at.how = at.how.max(Some(*how));
    }
    let seen = Seen::default();
    let there = reread_node(notebook, wanted, &seen);
    let unsure = seen.unsure.load(Ordering::Relaxed);
    links.learn(seen);
    match (unsure, there) {
        (true, _) => Outcome::Unsure,
        (_, true) => Outcome::Done,
        (_, false) => Outcome::Gone,
    }
}

/// Reads what is wanted of `node` again; `false` when it is not there any more.
fn reread_node(node: &mut Node, wanted: Wanted, seen: &Seen) -> bool {
    let Some(how) = wanted.how else { return reread_inside(node, wanted.inside, seen) };
    let known = std::mem::take(&mut node.children);
    let info = read_node(&node.path);
    let how = if info.as_ref().is_some_and(|info| same_folder(&node.info, info)) { how } else { Reread::Below };
    if how == Reread::Below {
        seen.left(node.path.clone());
    }
    seen.look(&node.path);
    let Some(info) = info else { return false };
    node.info = info;
    node.children = match how {
        Reread::Itself => known,
        Reread::Children => with_known(listed(&node.path, seen), known, seen),
        Reread::Below => with_known(listed(&node.path, seen), Vec::new(), seen),
    };
    how == Reread::Below || reread_inside(node, wanted.inside, seen)
}

/// Reads the nodes `wanted` below `node` again; `false` when `node` itself is not there any more.
fn reread_inside(node: &mut Node, mut wanted: HashMap<OsString, Wanted>, seen: &Seen) -> bool {
    if wanted.is_empty() {
        return true;
    }
    let mut known: Vec<(&mut Node, Wanted)> = Vec::new();
    for child in &mut node.children {
        if wanted.is_empty() {
            break;
        }
        if let Some(what) = child.path.file_name().and_then(|name| wanted.remove(name)) {
            known.push((child, what));
        }
    }
    let gone = |(child, what): (&mut Node, Wanted)| (!reread_node(child, what, seen)).then(|| child.path.clone());
    let gone: HashSet<PathBuf> = parallel::map(known, 1, gone).into_iter().flatten().collect();
    if !gone.is_empty() {
        node.children.retain(|child| !gone.contains(&child.path));
    }
    let new: Vec<OsString> = wanted.into_keys().filter(|name| is_node_name(&name.to_string_lossy())).collect();
    let as_known = gone.is_empty() && new.is_empty();
    if !new.is_empty() {
        add_new(node, new, seen);
    }
    node.children.sort_by(|a, b| {
        let name = |n: &Node| n.path.file_name().map(OsStr::to_string_lossy).unwrap_or_default().into_owned();
        a.info.order.cmp(&b.info.order).then_with(|| name(a).cmp(&name(b)))
    });
    // A folder that lost something, or has not what it should, may be gone itself.
    as_known || node.path.is_dir()
}

/// Adds the nodes in the folders `names` of `node`, which are not known yet. Only the folder's
/// names are listed: a name given with other letters in capitals than its folder has is not one.
fn add_new(node: &mut Node, names: Vec<OsString>, seen: &Seen) {
    let lower = |name: &OsStr| name.to_string_lossy().to_lowercase();
    let wanted: HashSet<String> = names.iter().map(|name| lower(name)).collect();
    if node.children.iter().filter_map(|c| c.path.file_name()).any(|known| wanted.contains(&lower(known))) {
        seen.unsure.store(true, Ordering::Relaxed);
        return;
    }
    let list = || fs::read_dir(&node.path).map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.path()).collect());
    let there: HashSet<PathBuf> = whole_listing(list).unwrap_or_default().into_iter().collect();
    let load = |name: OsString| {
        let path = node.path.join(name);
        if !there.contains(&path) {
            return None;
        }
        seen.look(&path);
        path.is_dir().then(|| read_node(&path)).flatten().and_then(|info| load_node(path, Some(info), seen, &[], 0))
    };
    let added: Vec<Node> = parallel::map(names, 1, load).into_iter().flatten().collect();
    node.children.extend(added);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops;
    use crate::settings::Settings;
    use crate::testing::TempDir;

    /// A synced folder's mount (onedriver) now and then lists a folder with one entry in it
    /// twice and another not at all: about one listing in seven hundred, measured on a OneDrive
    /// notebook. Taken as it came, that page or section showed twice in the pane and its
    /// neighbour was gone until the next refresh.
    #[test]
    fn a_listing_that_names_a_folder_twice_is_read_again() {
        let whole = vec![PathBuf::from("a"), PathBuf::from("b"), PathBuf::from("c")];
        let torn = vec![PathBuf::from("a"), PathBuf::from("c"), PathBuf::from("c")];
        let mut reads = vec![torn, whole.clone()].into_iter();
        let mut asked = 0;
        let got = whole_listing(|| {
            asked += 1;
            Ok(reads.next().expect("asked again after the whole listing"))
        })
        .expect("listing");
        assert_eq!((got, asked), (whole, 2));
    }

    #[test]
    fn a_reread_that_fails_after_a_torn_listing_keeps_what_the_torn_one_had() {
        let torn = vec![PathBuf::from("a"), PathBuf::from("a"), PathBuf::from("b")];
        let mut reads = vec![Ok(torn), Err(std::io::Error::other("gone"))].into_iter();
        let got = whole_listing(|| reads.next().expect("read once more")).expect("listing");
        assert_eq!(got, vec![PathBuf::from("a"), PathBuf::from("b")]);
    }

    #[test]
    fn a_listing_torn_every_time_still_names_each_folder_once() {
        let torn = vec![PathBuf::from("b"), PathBuf::from("a"), PathBuf::from("b")];
        let got = whole_listing(|| Ok(torn.clone())).expect("listing");
        assert_eq!(got, vec![PathBuf::from("a"), PathBuf::from("b")]);
    }

    #[test]
    fn each_page_is_listed_once() {
        let t = TempDir::new("tree-once");
        let s = Settings::at(t.path().join("s.toml"));
        let nb = ops::create_notebook(t.path(), "Book", None, &s).expect("notebook");
        for title in ["One", "Two", "Three"] {
            ops::create_node(&nb, title, NodeKind::Page, Some(PageFormat::Cmgfm), &s).expect("page");
        }
        let tree = load_tree(&nb).expect("tree");
        let mut titles: Vec<&str> = tree.children.iter().map(|c| c.info.title.as_str()).collect();
        titles.sort();
        assert_eq!(titles, ["One", "Three", "Two"]);
    }

    #[test]
    fn reads_a_page_and_a_container() {
        let t = TempDir::new("tree1");
        let s = Settings::at(t.path().join("s.toml"));
        let nb = ops::create_notebook(t.path(), "My Notebook", None, &s).expect("notebook");
        let page = ops::create_node(&nb, "First page", NodeKind::Page, Some(PageFormat::Cmgfm), &s).expect("page");
        let info = read_node(&page).expect("page info");
        assert_eq!((info.kind, info.title.as_str(), info.format), (NodeKind::Page, "First page", Some(PageFormat::Cmgfm)));
        assert!(!info.id.is_empty());
        let nb_info = read_node(&nb).expect("nb info");
        assert_eq!((nb_info.kind, nb_info.format), (NodeKind::Notebook, Some(PageFormat::Html)));
    }

    #[test]
    fn display_paths_drop_the_windows_verbatim_prefix() {
        assert_eq!(display_path(Path::new(r"\\?\D:\notes\nb")), r"D:\notes\nb");
        assert_eq!(display_path(Path::new(r"\\?\UNC\VBoxSvr\C_DRIVE\nb")), r"\\VBoxSvr\C_DRIVE\nb");
        assert_eq!(display_path(Path::new(r"\\server\share\nb")), r"\\server\share\nb");
        assert_eq!(display_path(Path::new("/home/me/notes")), "/home/me/notes");
    }

    /// The tree reads only the start of each page, so what it shows must not depend on how long
    /// the head is or on what comes after it.
    #[test]
    fn a_page_is_known_by_its_head_however_long_the_head_or_the_page() {
        let t = TempDir::new("tree-heads");
        let s = Settings::at(t.path().join("s.toml"));
        let nb = ops::create_notebook(t.path(), "Book", None, &s).expect("notebook");
        for format in PageFormat::ALL {
            // Around the size of the first read, and well past it.
            for padding in [0, 3_700, 4_000, 4_096, 9_000, 70_000] {
                let page = ops::create_node(&nb, "Long head", NodeKind::Page, Some(format), &s).expect("page");
                let (_, file) = page_file(&page).expect("file");
                let text = fs::read_to_string(&file).expect("read");
                let filler = "é".repeat(padding / 2);
                let (head, with_title) = match format {
                    PageFormat::Html => ("<head>", format!("<head>\n<meta name=\"filler\" content=\"{filler}\">")),
                    PageFormat::Cmgfm => ("---\n", format!("---\nfiller: {filler}\n")),
                };
                let text = text.replacen(head, &with_title, 1);
                fs::write(&file, format!("{text}\n{}", "words after the head ".repeat(5_000))).expect("write");
                let info = read_node(&page).expect("node");
                assert_eq!(info.title, "Long head", "{format:?} with {padding} bytes of filler");
                assert!(!info.id.is_empty() && info.order > 0 && info.updated.is_some(), "{format:?} with {padding}: {info:?}");
            }
        }
    }

    /// Both readers of a page's head must see the same one, whatever ends its first line.
    #[test]
    fn a_head_is_found_whatever_space_follows_its_marks() {
        let t = TempDir::new("tree-head-marks");
        for (open, close) in
            [("---", "---"), ("---\u{a0}", "---"), ("---", "---\u{3000}"), ("\u{feff}---", "--- "), ("---\r", "---\r"), ("--- x", "---")]
        {
            let text = format!("{open}\ntitle: Known\n{close}\nbody\n");
            fs::write(t.path().join("index.md"), &text).expect("write");
            let whole = raw_title(PageFormat::Cmgfm, &text).unwrap_or_else(|| UNTITLED_PAGE.to_string());
            assert_eq!(read_node(t.path()).expect("node").title, whole, "{text:?}");
        }
    }

    #[test]
    fn a_page_with_no_head_is_untitled() {
        let t = TempDir::new("tree-headless");
        for (file, text) in
            [("index.md", "# Only words\n\n---\ntitle: not a head\n---\n"), ("index.md", "---\ntitle: never closed\n"), ("index.md", "")]
        {
            fs::write(t.path().join(file), text).expect("write");
            let info = read_node(t.path()).expect("node");
            assert_eq!((info.title.as_str(), info.id.as_str(), info.order), (UNTITLED_PAGE, "", 0), "{text:?}");
        }
    }

    #[test]
    fn the_children_of_a_folder_come_in_order_with_what_each_says() {
        let t = TempDir::new("tree-children");
        let s = Settings::at(t.path().join("s.toml"));
        let nb = ops::create_notebook(t.path(), "Book", None, &s).expect("notebook");
        for title in ["Zebra", "Apple"] {
            ops::create_node(&nb, title, NodeKind::Section, None, &s).expect("section");
        }
        fs::create_dir(nb.join("not-a-node")).expect("plain folder");
        let titles: Vec<String> = children(&nb).into_iter().map(|(_, info)| info.title).collect();
        assert_eq!(titles, ["Zebra", "Apple"]);
        assert_eq!(child_dirs(&nb).len(), 3, "a plain folder is still a child folder");
    }

    /// A notebook with two sections, each with pages and a subpage.
    fn book(t: &TempDir) -> (Settings, PathBuf, [PathBuf; 2], Vec<PathBuf>) {
        let s = Settings::at(t.path().join("s.toml"));
        let nb = ops::create_notebook(t.path(), "Book", None, &s).expect("notebook");
        let sections = ["One", "Two"].map(|title| ops::create_node(&nb, title, NodeKind::Section, None, &s).expect("section"));
        let mut pages = Vec::new();
        for section in &sections {
            for title in ["A", "B", "C"] {
                pages.push(ops::create_node(section, title, NodeKind::Page, None, &s).expect("page"));
            }
            ops::create_node(&pages[pages.len() - 1], "Sub", NodeKind::Page, None, &s).expect("subpage");
        }
        (s, nb, sections, pages)
    }

    #[test]
    fn reading_only_what_changed_gives_the_tree_a_whole_load_gives() {
        let t = TempDir::new("tree-reread");
        let (s, nb, [one, two], pages) = book(&t);
        let mut tree = load_tree(&nb).expect("tree");
        let links = &mut Links::default();
        let mut check = |what: &str, places: &[(PathBuf, Reread)]| {
            assert_eq!(reread(&mut tree, places, links), Outcome::Done, "{what}");
            assert_eq!(Some(&tree), load_tree(&nb).as_ref(), "{what}");
        };
        ops::set_title(&pages[0], "Renamed").expect("title");
        check("a title", &[(pages[0].clone(), Reread::Itself)]);
        ops::move_page(&pages[0], false).expect("move");
        check("two pages change places", &[(pages[0].clone(), Reread::Itself), (pages[1].clone(), Reread::Itself)]);
        let new = ops::create_node(&one, "New", NodeKind::Page, None, &s).expect("page");
        let deep = ops::create_node(&new, "Deep", NodeKind::Page, None, &s).expect("subpage");
        check("a page in a page not known yet", &[(deep, Reread::Itself)]);
        ops::move_node(&pages[2], &two).expect("move");
        check("a page moved to another section", &[(pages[2].clone(), Reread::Below), (two.clone(), Reread::Children)]);
        fs::remove_dir_all(&one).expect("delete");
        check("a section gone, told of by a page in it", &[(pages[0].clone(), Reread::Below)]);
        fs::create_dir(two.join("plain")).expect("folder");
        check(
            "folders that are not nodes",
            &[(two.join("plain"), Reread::Below), (pages[3].join("assets"), Reread::Below), (two.join("never"), Reread::Below)],
        );
        fs::remove_file(two.join("_node.toml")).expect("no node file");
        check("a section that is a node no more", &[(two.clone(), Reread::Itself)]);
        fs::remove_dir_all(&nb).expect("delete");
        assert_eq!(reread(&mut tree, &[(two, Reread::Below)], &mut Links::default()), Outcome::Gone);
    }

    #[test]
    fn a_new_name_that_differs_only_in_its_capitals_is_not_trusted() {
        let t = TempDir::new("tree-capitals");
        let (_, nb, [one, _], _) = book(&t);
        let mut tree = load_tree(&nb).expect("tree");
        let other = one.with_file_name("ONE");
        assert_eq!(reread(&mut tree, &[(other, Reread::Below)], &mut Links::default()), Outcome::Unsure);
    }

    #[test]
    fn a_plain_folder_is_not_a_node() {
        let t = TempDir::new("tree2");
        assert!(read_node(t.path()).is_none());
        assert!(load_notebooks(t.path()).is_empty());
    }

    #[test]
    fn children_are_ordered_and_assets_are_hidden() {
        let t = TempDir::new("tree3");
        let s = Settings::at(t.path().join("s.toml"));
        let nb = ops::create_notebook(t.path(), "NB", None, &s).expect("nb");
        let a = ops::create_node(&nb, "Zed", NodeKind::Section, None, &s).expect("a");
        let b = ops::create_node(&nb, "Alpha", NodeKind::Section, None, &s).expect("b");
        let p = ops::create_node(&a, "Page", NodeKind::Page, None, &s).expect("p");
        assert_eq!(child_dirs(&nb), vec![a.clone(), b.clone()], "created order wins over name");
        assert!(p.join("assets").is_dir());
        assert!(child_dirs(&p).is_empty(), "assets is not a child");
    }

    #[test]
    fn counts_depth_and_branches() {
        let t = TempDir::new("tree4");
        let s = Settings::at(t.path().join("s.toml"));
        let nb = ops::create_notebook(t.path(), "NB", None, &s).expect("nb");
        let sec = ops::create_node(&nb, "S", NodeKind::Section, None, &s).expect("s");
        let mut p = ops::create_node(&sec, "L0", NodeKind::Page, None, &s).expect("p");
        for i in 1..=9 {
            p = ops::create_node(&p, &format!("L{i}"), NodeKind::Page, None, &s).expect("sub");
        }
        let tree = load_tree(&nb).expect("tree");
        assert_eq!(tree.count(), 12);
        assert_eq!(tree.depth(), 12, "notebook, section and ten pages: no depth limit");
        let mut branches = Vec::new();
        tree.branches(&mut branches);
        assert_eq!(branches.len(), 11);
    }

    /// A link inside a section that points back at the notebook must not recurse
    /// without end, and a folder linked in from elsewhere must still load.
    #[cfg(unix)]
    #[test]
    fn a_link_loop_is_cut_and_a_linked_folder_still_loads() {
        let t = TempDir::new("tree-loop");
        let s = Settings::at(t.path().join("s.toml"));
        let nb = ops::create_notebook(t.path(), "Book", None, &s).expect("notebook");
        let sec = ops::create_node(&nb, "Section", NodeKind::Section, None, &s).expect("section");
        let elsewhere = ops::create_notebook(t.path(), "Elsewhere", None, &s).expect("elsewhere");
        let far = ops::create_node(&elsewhere, "Far section", NodeKind::Section, None, &s).expect("far section");
        ops::create_node(&far, "Far page", NodeKind::Page, Some(PageFormat::Cmgfm), &s).expect("far page");
        std::os::unix::fs::symlink(&nb, sec.join("loop")).expect("loop link");
        std::os::unix::fs::symlink(&far, sec.join("linked")).expect("linked folder");

        let tree = load_tree(&nb).expect("tree");
        assert_eq!(tree.children.len(), 1, "only the section is listed");
        let section = &tree.children[0];
        assert!(section.children.iter().all(|c| !c.path.ends_with("loop")), "the loop link is cut");
        let linked = section.children.iter().find(|c| c.path.ends_with("linked")).expect("the linked folder loads");
        assert_eq!(linked.info.title, "Far section");
        assert_eq!(linked.children.len(), 1, "the linked folder brings its page");
        assert_eq!(linked.children[0].info.title, "Far page");
    }

    /// A page whose content file is not readable text is marked and named for its
    /// folder, sorts after its siblings, and is skipped by a reorder instead of
    /// failing it part way through.
    #[test]
    fn an_unreadable_page_is_marked_and_skipped_by_reorder() {
        let t = TempDir::new("tree-unreadable");
        let s = Settings::at(t.path().join("s.toml"));
        let nb = ops::create_notebook(t.path(), "Book", None, &s).expect("notebook");
        let sec = ops::create_node(&nb, "Section", NodeKind::Section, None, &s).expect("section");
        let broken = ops::create_node(&sec, "Real title", NodeKind::Page, Some(PageFormat::Html), &s).expect("broken page");
        let good = ops::create_node(&sec, "Good page", NodeKind::Page, Some(PageFormat::Html), &s).expect("good page");
        let bytes: &[u8] = b"<html><head><title>Real \xff title</title></head><body>Words</body></html>";
        fs::write(broken.join("index.html"), bytes).expect("write unreadable page");

        let info = read_node(&broken).expect("broken page info");
        assert!(info.unreadable, "the page is marked unreadable");
        assert_ne!(info.title, UNTITLED_PAGE, "it is not shown as an untitled page");
        assert!(info.title.ends_with("(unreadable)"), "the title says so: {}", info.title);

        let tree = load_tree(&nb).expect("tree");
        let pages = &tree.children[0].children;
        assert_eq!(pages.len(), 2, "both pages are listed");
        assert_eq!(pages[1].path, broken, "the unreadable page sorts last");

        ops::renumber_children(&sec).expect("reorder skips the unreadable page");
        assert_eq!(fs::read(broken.join("index.html")).expect("bytes kept"), bytes, "its file is untouched");
        assert!(!read_node(&good).expect("good page info").unreadable);
    }
}
