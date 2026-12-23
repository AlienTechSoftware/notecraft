//! Lists of pages from across the notebooks: those changed lately, those each person changed, and
//! when each was last changed. They are made away from the window's thread (see `offthread`).

use notecraft_model::NodeKind;
use notecraft_store::authors;
use notecraft_store::recent::Edited;
use notecraft_store::tree::{Node, load_notebooks, load_tree, read_node};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Every notebook that is open, read from disk: those in the notebooks folder at `root` and those
/// opened from elsewhere.
pub fn read_notebooks(root: &Path, elsewhere: &[PathBuf]) -> Vec<Node> {
    let mut notebooks = load_notebooks(root);
    for dir in elsewhere {
        if let Some(notebook) = load_tree(dir)
            && !notebooks.iter().any(|n| n.path == notebook.path)
        {
            notebooks.push(notebook);
        }
    }
    notebooks
}

/// Calls `see` with every page below `node`, the title of its notebook and the groups and section
/// it is in, in the order the page list shows them.
fn each_page<'a>(node: &'a Node, trail: &mut Vec<String>, see: &mut impl FnMut(&'a Node, &[String])) {
    for child in &node.children {
        if child.info.kind == NodeKind::Page {
            see(child, trail);
            each_page(child, trail, see);
        } else {
            trail.push(child.info.title.clone());
            each_page(child, trail, see);
            trail.pop();
        }
    }
}

/// The pages changed at or after `since`, newest first, as `recent::edited` lists them. The time
/// each page keeps is in the tree already; only a page that keeps none has its file asked, and
/// that is left out when `files` is false.
pub fn edited(notebooks: &[Node], since: Option<i64>, files: bool) -> Vec<Edited> {
    let mut out = Vec::new();
    for notebook in notebooks {
        each_page(notebook, &mut Vec::new(), &mut |page, trail| {
            let kept = page.info.updated.as_deref().and_then(notecraft_model::time::secs_from_iso);
            let at = kept.or_else(|| files.then(|| notecraft_store::recent::changed_at(&page.path)).flatten());
            if let Some(at) = at
                && since.is_none_or(|s| at >= s)
            {
                out.push(Edited {
                    page: page.path.clone(),
                    title: page.info.title.clone(),
                    notebook: notebook.info.title.clone(),
                    section: trail.to_vec(),
                    at,
                    stamped: kept.is_some(),
                });
            }
        });
    }
    out.sort_by_key(|e| std::cmp::Reverse(e.at));
    out
}

/// Every page with who changed it, for History > Find by Author.
pub struct ByAuthor {
    pub pages: Vec<authors::Page>,
    /// When each of `pages` was last changed, as it keeps it itself.
    pub when: Vec<Option<String>>,
    /// The names, each with how many pages it changed, and how many pages keep no name.
    pub names: Vec<(String, usize)>,
    pub unknown: usize,
}

impl ByAuthor {
    pub fn read(notebooks: &[Node]) -> ByAuthor {
        let pages = authors::pages(notebooks);
        let mut when = Vec::with_capacity(pages.len());
        for notebook in notebooks {
            each_page(notebook, &mut Vec::new(), &mut |page, _| when.push(page.info.updated.clone()));
        }
        let (names, unknown) = authors::names(&pages);
        ByAuthor { pages, when, names, unknown }
    }

    /// Leaves out the pages in `section`, which was locked.
    pub fn leave_out(&mut self, section: &Path) {
        let kept = std::mem::take(&mut self.pages).into_iter().zip(std::mem::take(&mut self.when));
        (self.pages, self.when) = kept.filter(|(page, _)| !page.page.starts_with(section)).unzip();
        (self.names, self.unknown) = authors::names(&self.pages);
    }

    /// The places in `pages` of those `author` changed, or with `None` of those with no name.
    pub fn by(&self, author: Option<&str>) -> Vec<usize> {
        let wanted = |page: &authors::Page| match author {
            Some(name) => page.authors.names.iter().any(|n| n == name),
            None => page.authors.unknown(),
        };
        self.pages.iter().enumerate().filter(|(_, page)| wanted(page)).map(|(at, _)| at).collect()
    }
}

/// The page file last seen in each page's folder, with its length and time, and when the page
/// says it was changed: a file that is as it was is not opened again.
#[derive(Default)]
pub struct Stamps(HashMap<PathBuf, (u64, SystemTime, Option<String>)>, crate::changed::Changed);

impl Stamps {
    /// A sync can preserve both file length and time. Remember just the changed folders
    /// until the worker next looks at the pages.
    pub fn changed(&mut self, folders: &[PathBuf], checking: bool) {
        if checking || !self.0.is_empty() {
            self.1.note(folders);
        }
    }

    /// Keep changes reported while the worker had the stamps.
    pub fn take_from(&mut self, worker: Stamps) {
        self.0 = worker.0;
    }

    /// When each of `pages` says it was last changed, from disk.
    pub fn of(&mut self, pages: &[(PathBuf, String)]) -> Vec<Option<String>> {
        let mut known = std::mem::take(&mut self.0);
        let changed = self.1.take().map(|folders| folders.into_iter().collect::<std::collections::HashSet<_>>());
        if changed.as_ref().is_some_and(|folders| folders.is_empty()) {
            known.clear();
        }
        let mut out = Vec::with_capacity(pages.len());
        for (dir, _) in pages {
            let now = file_stamp(dir);
            let same = known.get(dir).filter(|(len, at, _)| {
                now == Some((*len, *at)) && !changed.as_ref().is_some_and(|folders| dir.ancestors().any(|p| folders.contains(p)))
            });
            let updated = same.map_or_else(|| read_node(dir).and_then(|n| n.updated), |(_, _, updated)| updated.clone());
            // A file changed this lately can change again with the same time: some disks keep
            // times to two seconds.
            if let Some((len, at)) = now
                && at.elapsed().is_ok_and(|age| age > Duration::from_secs(2))
                // None can also say that the file could not be read just now.
                && (updated.is_some() || can_be_read(dir))
            {
                self.0.insert(dir.clone(), (len, at, updated.clone()));
            }
            out.push(updated);
        }
        out
    }
}

/// Whether the start of a page's file can be read, where its date would be.
fn can_be_read(dir: &Path) -> bool {
    use std::io::Read as _;
    let start = |file| std::fs::File::open(file)?.read(&mut [0; 4096]);
    notecraft_store::tree::page_file(dir).is_some_and(|(_, file)| start(file).is_ok())
}

/// Nothing on the web, whose files keep no times: each page is read again there.
fn file_stamp(dir: &Path) -> Option<(u64, SystemTime)> {
    if cfg!(target_arch = "wasm32") {
        return None;
    }
    let (_, file) = notecraft_store::tree::page_file(dir)?;
    let found = std::fs::metadata(file).ok()?;
    Some((found.len(), found.modified().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_model::PageFormat;
    use notecraft_store::testing::TempDir;
    use notecraft_store::{Settings, ops};

    /// A notebook with a section of two pages, one with a subpage, and a page that keeps no time.
    fn notebook(t: &TempDir) -> (PathBuf, Vec<PathBuf>) {
        let s = Settings::at(t.path().join("s.toml"));
        let root = t.path().join("nb");
        let nb = ops::create_notebook(&root, "Work", None, &s).expect("notebook");
        let section = ops::create_node(&nb, "Plans", NodeKind::Section, None, &s).expect("section");
        let one = ops::create_node(&section, "One", NodeKind::Page, Some(PageFormat::Html), &s).expect("page");
        let sub = ops::create_node(&one, "Sub", NodeKind::Page, Some(PageFormat::Cmgfm), &s).expect("subpage");
        let plain = ops::create_node(&section, "Plain", NodeKind::Page, Some(PageFormat::Cmgfm), &s).expect("page");
        std::fs::write(plain.join("index.md"), "just words\n").expect("write");
        (root, vec![one, sub, plain])
    }

    fn set_updated(page: &Path, to: &str) {
        let file = page.join("index.md");
        let text = std::fs::read_to_string(&file).expect("read");
        let lines: Vec<String> = text.lines().map(|l| if l.starts_with("updated:") { format!("updated: {to}") } else { l.into() }).collect();
        std::fs::write(&file, lines.join("\n")).expect("write");
    }

    #[test]
    fn pages_changed_lately_are_those_the_store_lists() {
        let t = TempDir::new("pagelists-recent");
        let (root, pages) = notebook(&t);
        set_updated(&pages[1], "2026-01-02T03:04:05Z");
        let notebooks = read_notebooks(&root, &[]);
        assert_eq!(edited(&notebooks, None, true), notecraft_store::recent::edited(&notebooks, None));
        let since = notecraft_model::time::secs_from_iso("2026-06-01T00:00:00Z");
        assert_eq!(edited(&notebooks, since, true), notecraft_store::recent::edited(&notebooks, since));
        assert_eq!(edited(&notebooks, None, false).len(), 2, "without its file a page that keeps no time is left out");
    }

    #[test]
    fn pages_by_author_are_those_the_store_lists() {
        let t = TempDir::new("pagelists-authors");
        let (root, pages) = notebook(&t);
        let body = notecraft_store::page::load_page(&pages[0]).expect("page").body;
        notecraft_store::page::save_body_by(&pages[0], &body, Some("Ada")).expect("save");
        let notebooks = read_notebooks(&root, &[]);
        let found = ByAuthor::read(&notebooks);
        assert_eq!(found.pages, authors::pages(&notebooks));
        assert_eq!((found.names.clone(), found.unknown), (vec![("Ada".to_string(), 1)], 2));
        assert_eq!((found.by(Some("Ada")), found.by(None)), (vec![1], vec![0, 2]), "the page with no order of its own is listed first");
    }

    #[test]
    fn a_page_changed_by_another_program_has_its_new_time_read() {
        let t = TempDir::new("pagelists-stamps");
        let (_, pages) = notebook(&t);
        let asked = [(pages[1].clone(), String::new())];
        let mut stamps = Stamps::default();
        set_updated(&pages[1], "2026-01-02T03:04:05Z");
        let file = pages[1].join("index.md");
        let old = SystemTime::now() - Duration::from_secs(60);
        std::fs::File::options().write(true).open(&file).expect("open").set_modified(old).expect("time");
        assert_eq!(stamps.of(&asked), [Some("2026-01-02T03:04:05Z".to_string())]);
        assert_eq!(stamps.0.len(), 1, "kept, as it has not changed for a while");
        assert_eq!(stamps.of(&asked), [Some("2026-01-02T03:04:05Z".to_string())]);
        // The same length, as a stamp always has.
        set_updated(&pages[1], "2026-05-06T07:08:09Z");
        assert_eq!(stamps.of(&asked), [Some("2026-05-06T07:08:09Z".to_string())]);
        assert!(stamps.0.is_empty(), "just changed, so not kept yet");
        std::fs::remove_dir_all(&pages[1]).expect("remove");
        assert_eq!(stamps.of(&asked), [None]);
    }

    #[cfg(unix)]
    #[test]
    fn a_page_that_could_not_be_read_is_asked_again() {
        use std::os::unix::fs::PermissionsExt as _;
        let t = TempDir::new("pagelists-unreadable");
        let (_, pages) = notebook(&t);
        set_updated(&pages[1], "2026-01-02T03:04:05Z");
        let file = pages[1].join("index.md");
        let old = SystemTime::now() - Duration::from_secs(60);
        std::fs::File::options().write(true).open(&file).expect("open").set_modified(old).expect("time");
        let mode = |mode| std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).expect("permissions");
        mode(0o000);
        // Whoever may read everything cannot be kept out.
        let kept_out = std::fs::read(&file).is_err();
        let (asked, mut stamps) = ([(pages[1].clone(), String::new())], Stamps::default());
        let first = stamps.of(&asked);
        assert!(!kept_out || first == [None]);
        mode(0o600);
        assert_eq!(stamps.of(&asked), [Some("2026-01-02T03:04:05Z".to_string())]);
    }
}
