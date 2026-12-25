//! The tree in memory after a command, or after `refresh_folders`, is the tree a new session reads
//! from the same folders, and only what changed was read again.

use notecraft_engine::{InvocationOrigin, Output, Params, Session, registry};
use notecraft_store::protect;
use notecraft_store::testing::TempDir;
use notecraft_store::tree::Node;
use notecraft_store::{NodeKind, Settings, ops};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn session(t: &TempDir) -> Session {
    Session::new(&t.path().join("notebooks"), Settings::at(t.path().join("settings.toml"))).expect("session")
}

/// What a new session reads.
fn fresh(s: &Session) -> Vec<Node> {
    Session::new(s.root(), s.settings.clone()).expect("a new session").tree().to_vec()
}

fn params(p: &[(&str, &str)]) -> Params {
    p.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn text(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn path_of(output: Output) -> PathBuf {
    match output {
        Output::Path(p) => p,
        other => panic!("expected a path, got {other:?}"),
    }
}

fn find<'a>(nodes: &'a [Node], path: &Path) -> Option<&'a Node> {
    nodes.iter().find_map(|n| if n.path == path { Some(n) } else { find(&n.children, path) })
}

fn find_mut<'a>(nodes: &'a mut [Node], path: &Path) -> Option<&'a mut Node> {
    nodes.iter_mut().find_map(|n| if n.path == path { Some(n) } else { find_mut(&mut n.children, path) })
}

/// Runs commands on a session with a page far from anything they change. Before each, the page is
/// given another title behind the session's back: a command that reads the whole tree again shows it.
struct Watched {
    s: Session,
    far: PathBuf,
    ran: BTreeSet<String>,
    runs: usize,
}

impl Watched {
    fn new(t: &TempDir) -> Watched {
        let s = session(t);
        let notebook = ops::create_notebook(s.root(), "Far", None, &s.settings).expect("notebook");
        let section = ops::create_node(&notebook, "Section", NodeKind::Section, None, &s.settings).expect("section");
        let far = ops::create_node(&section, "Far page", NodeKind::Page, None, &s.settings).expect("page");
        let mut s = s;
        s.refresh();
        Watched { s, far, ran: BTreeSet::new(), runs: 0 }
    }

    fn run(&mut self, id: &str, p: &[(&str, &str)]) -> Output {
        self.ran.insert(id.to_string());
        let known = find(self.s.tree(), &self.far).expect("the far page").info.title.clone();
        self.runs += 1;
        ops::set_title(&self.far, &format!("Far page {}", self.runs)).expect("title");
        let output = self.s.run_with_origin(id, &params(p), InvocationOrigin::LocalUi).unwrap_or_else(|e| panic!("{id} {p:?}: {e}"));
        assert_eq!(find(self.s.tree(), &self.far).expect("the far page").info.title, known, "{id} read a page it did not change");
        // All else must be right already: only the far page may differ from what is on disk.
        let known = find(self.s.tree(), &self.far).expect("the far page").info.clone();
        let mut there = fresh(&self.s);
        find_mut(&mut there, &self.far).expect("the far page").info = known;
        assert_eq!(self.s.tree(), there, "{id} {p:?}");
        self.s.refresh_folders(std::slice::from_ref(&self.far));
        assert_eq!(self.s.tree(), fresh(&self.s), "{id} {p:?}");
        output
    }

    fn path(&mut self, id: &str, p: &[(&str, &str)]) -> PathBuf {
        path_of(self.run(id, p))
    }

    fn raw(&mut self, id: &str, p: &[(&str, &str)]) -> Output {
        self.s.run_with_origin(id, &params(p), InvocationOrigin::LocalUi).expect("command")
    }

    fn page(&mut self, parent: &Path, title: &str) -> PathBuf {
        self.path("node.create", &[("parent", &text(parent)), ("kind", "page"), ("title", title)])
    }

    fn section(&mut self, parent: &Path, title: &str) -> PathBuf {
        self.path("node.create", &[("parent", &text(parent)), ("kind", "section"), ("title", title)])
    }
}

#[test]
fn after_every_command_the_tree_is_what_is_on_disk() {
    let t = TempDir::new("tree-commands");
    let mut w = Watched::new(&t);
    let work = w.path("notebook.create", &[("name", "Work")]);
    let home = w.path("notebook.create", &[("name", "Home"), ("empty", "true")]);
    let away = t.path().join("elsewhere");
    std::fs::create_dir_all(&away).expect("folder");
    let cloud = w.path("notebook.create", &[("name", "Cloud"), ("folder", &text(&away))]);

    let plans = w.section(&work, "Plans");
    let notes = w.section(&home, "Notes");
    let group = w.path("node.create", &[("parent", &text(&home)), ("kind", "section-group"), ("title", "Group")]);
    let sealed = w.section(&work, "Sealed");
    w.page(&sealed, "Secret");
    protect::protect(&sealed, "pw").expect("protect");
    w.s.refresh_folders(std::slice::from_ref(&sealed));
    assert!(find(w.s.tree(), &sealed).expect("the locked section").children.is_empty(), "nothing in it stays in memory");

    let [a, b, c] = ["A", "B", "C"].map(|title| w.page(&plans, title));
    w.path("node.create", &[("parent", &text(&plans)), ("kind", "page"), ("order", "15")]);
    let sub = w.path("node.demote", &[("path", &text(&b))]);
    w.page(&sub, "Below B");
    let b = w.path("node.promote", &[("path", &text(&sub))]);
    w.run("node.move_down", &[("path", &text(&a))]);
    w.run("node.move_up", &[("path", &text(&c))]);
    w.run("node.renumber", &[("path", &text(&plans))]);
    w.run("node.title", &[("path", &text(&c)), ("title", "C again")]);
    w.run("node.title", &[("path", &text(&home)), ("title", "At home")]);
    w.run("node.color", &[("path", &text(&plans)), ("color", "teal")]);

    // Into another notebook, back before a page, and a section into a group of its own notebook.
    let b = w.path("node.move", &[("path", &text(&b)), ("to", &text(&notes))]);
    let b = w.path("node.place", &[("path", &text(&b)), ("to", &text(&plans)), ("before", &text(&c))]);
    let notes = w.path("node.move", &[("path", &text(&notes)), ("to", &text(&group))]);
    let copy = w.path("node.copy", &[("path", &text(&plans)), ("to", &text(&cloud))]);
    w.run("page.from_template", &[("parent", &text(&notes)), ("template", "builtin:meeting-notes")]);
    w.run("section.merge", &[("path", &text(&copy)), ("into", &text(&notes))]);
    w.run("node.place", &[("path", &text(&cloud)), ("before", &text(&work))]);

    // Deleted, and brought back; a section with its pages, and a page for good.
    for deleted in [&b, &plans] {
        w.run("node.delete", &[("path", &text(deleted))]);
        let bin = w.raw("recycle.list", &[("notebook", &text(&work))]);
        let Output::Recycled(items) = bin else { panic!("expected the bin, got {bin:?}") };
        w.run("recycle.restore", &[("notebook", &text(&work)), ("id", &items[0].id)]);
    }
    w.run("node.delete", &[("path", &text(&b))]);
    let Output::Recycled(items) = w.raw("recycle.list", &[("notebook", &text(&work))]) else { panic!("the bin") };
    w.run("recycle.purge", &[("notebook", &text(&work)), ("id", &items[0].id)]);

    let backups = text(&t.path().join("backups"));
    let Output::Backups(made) = w.raw("backup.now", &[("folder", &backups), ("notebook", &text(&work))]) else { panic!("the backups") };
    let backup = text(&made[0].path);
    w.run("backup.restore", &[("backup", &backup)]);
    w.run("backup.restore", &[("backup", &backup), ("node", "plans")]);
    w.run("window.quick-note", &[]);
    w.run("window.quick-note", &[]);

    w.run("notebook.close", &[("path", &text(&home))]);
    w.run("notebook.close", &[("path", &text(&cloud))]);
    w.run("open.page", &[("path", &text(&home))]);
    w.run("open.page", &[("path", &text(&plans))]);
    w.run("notebook.open", &[("path", &text(&cloud))]);
    w.run("notebook.close", &[("path", &text(&away))]);

    let all: BTreeSet<String> = registry().iter().filter(|c| c.changes_tree).map(|c| c.id.to_string()).collect();
    assert_eq!(all.difference(&w.ran).collect::<Vec<_>>(), Vec::<&String>::new(), "a command that changes the tree is not tested here");
}

/// The tree says when a page last changed, and whether it is locked: commands that change only a
/// page do not read the tree again, and the next one that does shows it.
#[test]
fn a_page_saved_since_is_read_with_the_next_change() {
    let t = TempDir::new("tree-saved");
    let mut w = Watched::new(&t);
    let work = w.path("notebook.create", &[("name", "Work")]);
    let section = w.section(&work, "Section");
    let page = w.page(&section, "Page");
    w.raw("page.read_only", &[("path", &text(&page)), ("locked", "true")]);
    w.section(&work, "Other");
    assert!(find(w.s.tree(), &page).expect("page").info.read_only);
}

#[test]
fn refreshing_the_folders_that_changed_gives_what_is_on_disk() {
    let t = TempDir::new("tree-folders");
    let mut w = Watched::new(&t);
    let work = w.path("notebook.create", &[("name", "Work")]);
    let away = t.path().join("elsewhere");
    std::fs::create_dir_all(&away).expect("folder");
    let cloud = w.path("notebook.create", &[("name", "Cloud"), ("folder", &text(&away))]);
    let section = w.section(&work, "Section");
    let page = w.page(&section, "Page");
    let settings = w.s.settings.clone();
    let mut s = w.s;
    let mut check = |what: &str, folders: &[&Path]| {
        s.refresh_folders(&folders.iter().map(|f| f.to_path_buf()).collect::<Vec<_>>());
        assert_eq!(s.tree(), fresh(&s), "{what}");
    };
    let root = work.parent().expect("root").to_path_buf();
    check("nothing", &[]);
    let other = ops::create_notebook(&root, "Other", None, &settings).expect("notebook");
    let inner = ops::create_node(&other, "Inner", NodeKind::Section, None, &settings).expect("section");
    check("a notebook not known yet, told of by a section in it", &[&inner]);
    ops::set_title(&other, "A name").expect("title");
    check("a notebook's own name", &[&other]);
    std::fs::rename(&section, inner.join("moved")).expect("move");
    check("a section moved by another program", &[&section, &inner]);
    std::fs::write(inner.join("moved/page/assets/x.txt"), "x").expect("file");
    check("a page's files", &[&inner.join("moved/page/assets")]);
    std::fs::remove_dir_all(&other).expect("delete");
    check("a notebook gone", &[&other]);
    std::fs::remove_dir_all(&cloud).expect("delete");
    check("a notebook kept elsewhere gone", &[&cloud]);
    std::fs::create_dir_all(root.join("plain/deep")).expect("folders");
    check("folders that are not a notebook", &[&root.join("plain/deep"), &page, t.path()]);
    ops::create_notebook(&root, "Late", None, &settings).expect("notebook");
    check("the notebooks folder itself", &[&root]);
}

/// Folders shown through links, inside a notebook and beside the others.
#[cfg(unix)]
#[test]
fn a_change_shows_everywhere_a_link_shows_it() {
    use std::os::unix::fs::symlink;
    let t = TempDir::new("tree-links");
    let mut w = Watched::new(&t);
    let work = w.path("notebook.create", &[("name", "Work"), ("empty", "true")]);
    let home = w.path("notebook.create", &[("name", "Home"), ("empty", "true")]);
    let group = w.path("node.create", &[("parent", &text(&home)), ("kind", "section-group"), ("title", "Group")]);
    let shared = w.section(&group, "Shared");
    let page = w.page(&shared, "Page");
    let far = t.path().join("outside");
    std::fs::create_dir_all(&far).expect("folder");
    let linked = ops::create_notebook(&far, "Linked", None, &w.s.settings).expect("notebook");
    let there = ops::create_node(&linked, "There", NodeKind::Section, None, &w.s.settings).expect("section");

    let (in_work, beside) = (work.join("link"), w.s.root().join("beside"));
    symlink(&shared, &in_work).expect("link");
    symlink(&linked, &beside).expect("link");
    w.s.refresh_folders(&[in_work.clone(), beside.clone()]);
    assert_eq!(w.s.tree(), fresh(&w.s));
    assert!(find(w.s.tree(), &in_work.join("page")).is_some() && find(w.s.tree(), &beside.join("there")).is_some());

    // Each shows in both its places, whichever path it is given by.
    w.run("node.title", &[("path", &text(&in_work.join("page"))), ("title", "Through the link")]);
    w.run("node.title", &[("path", &text(&page)), ("title", "By its own path")]);
    let made = w.page(&in_work, "Second");
    w.run("node.move_up", &[("path", &text(&made))]);
    w.page(&beside.join("there"), "In the linked notebook");
    w.run("node.move", &[("path", &text(&made)), ("to", &text(&beside.join("there")))]);

    // What the link leads to goes, and comes back: the link shows it again.
    w.raw("node.delete", &[("path", &text(&group))]);
    assert_eq!(w.s.tree(), fresh(&w.s), "what it leads to is gone");
    let Output::Recycled(items) = w.raw("recycle.list", &[("notebook", &text(&home))]) else { panic!("the bin") };
    w.raw("recycle.restore", &[("notebook", &text(&home)), ("id", &items[0].id)]);
    assert_eq!(w.s.tree(), fresh(&w.s), "and is back");
    assert!(find(w.s.tree(), &in_work.join("page")).is_some());
    w.run("node.title", &[("path", &text(&page)), ("title", "After it came back")]);

    // The link leads somewhere else, and then is gone.
    std::fs::remove_file(&in_work).expect("unlink");
    symlink(&there, &in_work).expect("link");
    w.s.refresh_folders(std::slice::from_ref(&in_work));
    assert_eq!(w.s.tree(), fresh(&w.s), "it leads elsewhere");
    w.page(&in_work, "Shown by two links");
    std::fs::remove_file(&in_work).expect("unlink");
    w.s.refresh_folders(std::slice::from_ref(&in_work));
    assert_eq!(w.s.tree(), fresh(&w.s), "no link");
}

/// Many changes one after another, chosen by a repeatable random source.
#[test]
fn a_long_run_of_changes_keeps_the_tree_true() {
    let t = TempDir::new("tree-long-run");
    let mut s = session(&t);
    for name in ["One", "Two"] {
        let notebook = path_of(s.run("notebook.create", &params(&[("name", name)])).expect("notebook"));
        for title in ["Left", "Right"] {
            s.run("node.create", &params(&[("parent", &text(&notebook)), ("kind", "section"), ("title", title)])).expect("section");
        }
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(s.root().join("one/left"), s.root().join("two/link")).expect("link");
        s.refresh();
    }
    let mut dice = 0x9e37_79b9_7f4a_7c15_u64;
    let mut roll = |below: usize| {
        dice ^= dice << 13;
        dice ^= dice >> 7;
        dice ^= dice << 17;
        (dice % below as u64) as usize
    };
    let (mut done, mut deleted) = (0, 0);
    for step in 0..400 {
        let mut pages = Vec::new();
        let mut sections = Vec::new();
        let mut nodes: Vec<&Node> = s.tree().iter().collect();
        while let Some(n) = nodes.pop() {
            match n.info.kind {
                NodeKind::Page => pages.push(text(&n.path)),
                NodeKind::Section => sections.push(text(&n.path)),
                _ => {}
            }
            nodes.extend(&n.children);
        }
        let section = sections[roll(sections.len())].clone();
        let page = if pages.is_empty() { section.clone() } else { pages[roll(pages.len())].clone() };
        // More are made while there are few, so there is always something to move.
        let kinds = if pages.len() > 30 {
            0..12
        } else if pages.len() < 6 {
            12..14
        } else {
            0..14
        };
        let to = if roll(3) == 0 { page.clone() } else { section.clone() };
        let (id, p) = match kinds.start + roll(kinds.len()) {
            0 => ("node.move_up", vec![("path", page.as_str())]),
            1 => ("node.move_down", vec![("path", page.as_str())]),
            2 => ("node.demote", vec![("path", page.as_str())]),
            3 => ("node.promote", vec![("path", page.as_str())]),
            4 | 5 => ("node.move", vec![("path", pages.first().unwrap_or(&page).as_str()), ("to", to.as_str())]),
            6 | 7 => ("node.place", vec![("path", page.as_str()), ("to", section.as_str())]),
            8 => ("node.title", vec![("path", page.as_str()), ("title", "Again")]),
            9 | 10 => ("node.delete", vec![("path", page.as_str())]),
            11 => ("node.renumber", vec![("path", section.as_str())]),
            _ => ("node.create", vec![("parent", to.as_str()), ("kind", "page"), ("title", "New")]),
        };
        // Some are refused, such as a page into itself: that changes nothing.
        let ok = s.run(id, &params(&p)).is_ok();
        done += usize::from(ok);
        deleted += usize::from(ok && id == "node.delete");
        assert_eq!(s.tree(), fresh(&s), "step {step}: {id} {p:?}, done: {ok}");
    }
    assert!(done > 200 && deleted > 10, "most were done: {done}, {deleted} deleted");
}

/// Reading the tree again does not hold up a background save, which needs the notebook writer. A
/// section whose node file is a pipe stops the read there until the test writes to it.
#[cfg(unix)]
#[test]
fn the_writer_is_free_while_the_tree_is_read_again() {
    let t = TempDir::new("tree-writer");
    let mut s = session(&t);
    let notebook = path_of(s.run("notebook.create", &params(&[("name", "Work")])).expect("notebook"));
    let pipe = notebook.join("piped");
    std::fs::create_dir(&pipe).expect("folder");
    let pipe = pipe.join("_node.toml");
    assert!(std::process::Command::new("mkfifo").arg(&pipe).status().expect("mkfifo").success());
    let writer = notecraft_store::coordination::writer(s.root()).expect("writer");
    for (id, p) in [("tree.refresh", params(&[])), ("notebook.open", params(&[("path", &text(&notebook))]))] {
        std::thread::scope(|scope| {
            let command = scope.spawn(|| s.run(id, &p).map(|_| ()));
            // This opens once the read has.
            let mut open = std::fs::File::options().write(true).open(&pipe).expect("the read of the tree");
            let free = writer.try_lock().is_ok();
            std::io::Write::write_all(&mut open, b"kind = \"section\"\ntitle = \"Piped\"\n").expect("let it go on");
            drop(open);
            command.join().expect("thread").expect("command");
            assert!(free, "{id} held the writer while it read the tree");
        });
    }
}

#[test]
fn a_section_locked_in_another_window_keeps_nothing_in_memory() {
    let t = TempDir::new("tree-locked-elsewhere");
    let mut w = Watched::new(&t);
    let work = w.path("notebook.create", &[("name", "Work"), ("empty", "true")]);
    let section = w.section(&work, "Private");
    w.page(&section, "Secret");
    protect::protect(&section, "pw").expect("locked in another window");
    ops::create_node(&work, "Beside", NodeKind::Section, None, &w.s.settings).expect("section");
    w.section(&work, "Another");
    assert!(find(w.s.tree(), &section).expect("the section").children.is_empty(), "its pages were kept");
}

#[test]
fn another_section_in_the_same_place_has_its_own_pages() {
    let t = TempDir::new("tree-replaced");
    let mut w = Watched::new(&t);
    let work = w.path("notebook.create", &[("name", "Work"), ("empty", "true")]);
    let section = w.section(&work, "Plans");
    w.page(&section, "Old page");
    std::fs::remove_dir_all(&section).expect("a sync tool takes it away");
    let again = ops::create_node(&work, "Plans", NodeKind::Section, None, &w.s.settings).expect("and brings another");
    assert_eq!(again, section);
    ops::create_node(&again, "New page", NodeKind::Page, None, &w.s.settings).expect("page");
    w.section(&work, "Another");
}

#[test]
fn opening_a_page_the_tree_does_not_have_yet_adds_it() {
    let t = TempDir::new("tree-open-new");
    let mut w = Watched::new(&t);
    let work = w.path("notebook.create", &[("name", "Work"), ("empty", "true")]);
    let section = w.section(&work, "Plans");
    let page = ops::create_node(&section, "Made elsewhere", NodeKind::Page, None, &w.s.settings).expect("page");
    let sub = ops::create_node(&page, "And its subpage", NodeKind::Page, None, &w.s.settings).expect("subpage");
    assert_eq!(w.path("open.page", &[("path", &text(&sub))]), sub);
    assert!(find(w.s.tree(), &sub).is_some());
}

#[cfg(unix)]
#[test]
fn opening_a_new_page_through_a_linked_section_adds_it() {
    let t = TempDir::new("tree-open-linked");
    let mut w = Watched::new(&t);
    let work = w.path("notebook.create", &[("name", "Work"), ("empty", "true")]);
    // Beside the notebooks, in the notebooks folder: only the link is in one.
    let shared = w.s.root().join("shared");
    std::fs::create_dir(&shared).expect("folder");
    std::fs::write(shared.join("_node.toml"), "kind = \"section\"\ntitle = \"Shared\"\n").expect("section");
    let link = work.join("link");
    std::os::unix::fs::symlink(&shared, &link).expect("link");
    w.s.refresh();
    let page = ops::create_node(&shared, "Made elsewhere", NodeKind::Page, None, &w.s.settings).expect("page");
    let place = link.join(page.file_name().expect("name"));
    assert!(find(w.s.tree(), &place).is_none());
    w.path("open.page", &[("path", &text(&place))]);
    assert!(find(w.s.tree(), &place).is_some(), "{:?}", w.s.tree());
}
