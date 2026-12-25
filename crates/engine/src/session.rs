use crate::commands::{self, Output, Params};
use crate::error::EngineError;
use notecraft_store::tree::{self, Links, Node, Outcome, Reread};
use notecraft_store::{Settings, StoreError};
use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

/// A notebooks folder, the settings, and a cached copy of the tree.
pub struct Session {
    pub(crate) voice: craft_voice_core::VoiceSession,
    pub(crate) invocation_origin: crate::InvocationOrigin,
    root: PathBuf,
    /// Notebooks kept somewhere else and opened anyway. A notebook is a folder, so one can
    /// live outside the notebooks folder; opening it must not put away the others, which is
    /// why these sit beside the root rather than replacing it. Remembered in the settings.
    extra: Vec<PathBuf>,
    /// Notebooks inside the notebooks folder that have been put away. Remembered in settings.
    closed: Vec<PathBuf>,
    pub settings: Settings,
    tree: Vec<Node>,
    /// When all of the tree was last read: what changed on disk since may not be in it.
    read_at: std::time::SystemTime,
    /// The links to folders in the tree, so a folder that changed is found wherever it shows.
    links: Links,
    /// What the command being run did to the tree.
    touched: Touched,
    /// Whether a command is being run: the tree is read again once it has given up the writer.
    running: bool,
    /// The pages given to commands that do not change the tree, as they were given. One may have
    /// been saved, and the tree says when a page last changed, so they are read again with the
    /// next change to the tree.
    given: HashSet<String>,
    /// More pages were given than are noted.
    given_many: bool,
    /// The content explicitly prepared for review; writes always use this exact snapshot.
    pub(crate) export: Option<notecraft_store::export::Prepared>,
}

/// What a command did to the tree, noted by the command as it goes.
#[derive(Default)]
struct Touched {
    /// Whether the command said anything here. The whole tree is loaded after one that did not.
    told: bool,
    /// Load everything again.
    all: bool,
    /// Which notebooks are open, or their order, changed.
    notebooks: bool,
    folders: Vec<(PathBuf, Reread)>,
}

/// How the settings file keeps the list. A vertical bar cannot appear in a Windows path and
/// is vanishingly rare elsewhere, which makes it a safe separator for one line of them.
const OPEN_KEY: &str = "open_notebooks";
const CLOSED_KEY: &str = "closed_notebooks";
/// The order the notebooks were dragged into, wherever each is kept. Notebooks not named in it
/// keep their own order, after the ones that are.
const ORDER_KEY: &str = "notebook_order";
const SEP: char = '|';

impl Session {
    /// Opens (and creates, if needed) the notebooks folder `root`.
    pub fn new(root: &Path, settings: Settings) -> Result<Session, EngineError> {
        // The person's own tags are part of how every page is read (issue #259).
        if let Some(tags) = settings.custom_tags() {
            notecraft_model::tag::set_custom(&tags);
        }
        std::fs::create_dir_all(root).map_err(|e| StoreError::io("create", root, e))?;
        let root = std::fs::canonicalize(root).map_err(|e| StoreError::io("open", root, e))?;
        let extra =
            settings.get(OPEN_KEY).map(|v| v.split(SEP).map(str::trim).filter(|p| !p.is_empty()).map(PathBuf::from).collect()).unwrap_or_default();
        let closed =
            settings.get(CLOSED_KEY).map(|v| v.split(SEP).map(str::trim).filter(|p| !p.is_empty()).map(PathBuf::from).collect()).unwrap_or_default();
        let mut s = Session {
            root,
            extra,
            closed,
            settings,
            read_at: std::time::SystemTime::now(),
            tree: Vec::new(),
            links: Links::default(),
            touched: Touched::default(),
            running: false,
            given: HashSet::new(),
            given_many: false,
            export: None,
            voice: Default::default(),
            invocation_origin: Default::default(),
        };
        s.refresh();
        Ok(s)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Moves the session to another notebooks folder and lists the notebooks in it. The folder
    /// is created when it does not exist yet, as at start.
    pub fn set_root(&mut self, root: &Path) -> Result<(), EngineError> {
        std::fs::create_dir_all(root).map_err(|e| StoreError::io("create", root, e))?;
        self.root = std::fs::canonicalize(root).map_err(|e| StoreError::io("open", root, e))?;
        self.refresh();
        Ok(())
    }

    pub fn reviewed_export(&self) -> Option<&notecraft_store::export::Prepared> {
        self.export.as_ref()
    }

    /// The notebooks, as last read from disk. Commands that change the tree refresh it.
    pub fn tree(&self) -> &[Node] {
        &self.tree
    }

    /// Reads every notebook again.
    pub fn refresh(&mut self) {
        self.read_at = std::time::SystemTime::now();
        self.given.clear();
        self.given_many = false;
        self.links = Links::default();
        self.list_notebooks(Vec::new());
    }

    /// When all of the tree was last read, for watching the folders from then on.
    pub fn read_at(&self) -> std::time::SystemTime {
        self.read_at
    }

    /// Reads only `folders` again, each a notebook, group, section or page with everything below
    /// it, and puts them into the tree: new ones are added and ones that are gone taken away. The
    /// tree is then what [`Session::refresh`] would give, as long as nothing else changed on disk.
    /// Everything is read again when that cannot be told, for example for the notebooks folder
    /// itself.
    pub fn refresh_folders(&mut self, folders: &[PathBuf]) {
        // Looking up each takes longer than reading everything at once when there are very many.
        const MANY: usize = 1_000;
        if folders.len() > MANY {
            return self.refresh();
        }
        self.reread(folders.iter().map(|folder| (folder.clone(), Reread::Below)).collect(), false);
    }

    /// Reads `changed` again, and with `notebooks` also which notebooks are open and their order.
    fn reread(&mut self, changed: Vec<(PathBuf, Reread)>, mut notebooks: bool) {
        // With a link that leads nowhere, what would bring its folder back cannot be told.
        if self.given_many || self.links.places(&self.root).is_none() {
            return self.refresh();
        }
        let given: Vec<PathBuf> = self.given.drain().map(|page| self.root.join(page)).collect();
        let mut places: Vec<(PathBuf, Reread)> =
            given.iter().filter_map(|page| self.places(page)).flatten().map(|place| (place, Reread::Itself)).collect();
        for (folder, how) in changed {
            let Some(shown) = self.places(&folder) else { return self.refresh() };
            places.extend(shown.into_iter().map(|place| (place, how)));
        }
        for (place, _) in &places {
            let listed = self.tree.iter().any(|n| n.path == *place);
            let inside = self.tree.iter().any(|n| place.starts_with(&n.path)) || self.closed.iter().any(|p| place.starts_with(p) && place != p);
            let ours = place.starts_with(&self.root) || self.extra.iter().any(|p| place.starts_with(p));
            notebooks |= listed || (ours && !inside);
        }
        let mut kept = Vec::with_capacity(self.tree.len());
        for mut notebook in std::mem::take(&mut self.tree) {
            if places.iter().any(|(place, _)| place.starts_with(&notebook.path)) {
                match tree::reread(&mut notebook, &places, &mut self.links) {
                    Outcome::Done => {}
                    Outcome::Gone => {
                        notebooks = true;
                        continue;
                    }
                    Outcome::Unsure => return self.refresh(),
                }
            }
            kept.push(notebook);
        }
        if notebooks { self.list_notebooks(kept) } else { self.tree = kept }
    }

    /// Every place in the tree that shows `folder`, or `None` when that cannot be told.
    fn places(&self, folder: &Path) -> Option<Vec<PathBuf>> {
        let real = real_place(folder)?;
        // Above a notebook, or the notebooks folder: any notebook may have come or gone.
        if self.root.starts_with(&real) || self.extra.iter().any(|p| *p != real && p.starts_with(&real)) {
            return None;
        }
        let mut places = self.links.places(&real)?;
        // A link is itself in the tree, not only the folder it leads to, and may lead to another now.
        if let (Some(parent), Some(name)) = (folder.parent().and_then(real_place), folder.file_name()) {
            for place in self.links.places(&parent)?.into_iter().map(|p| p.join(name)) {
                if !places.contains(&place) {
                    places.push(place);
                }
            }
        }
        Some(places)
    }

    /// Lists the open notebooks again, reading what is in each except in the ones of `kept`.
    fn list_notebooks(&mut self, kept: Vec<Node>) {
        // The links to notebooks are found again below, and so are those in the notebooks read.
        self.links.retain(|link| kept.iter().any(|n| link != n.path && link.starts_with(&n.path)));
        let mut open = tree::notebooks_in(&self.root, &mut self.links);
        self.closed.retain(|p| p.is_dir());
        open.retain(|(path, _)| !self.closed.contains(path));
        // The notebooks opened from elsewhere, in the order they were opened, after the
        // ones in the notebooks folder. A folder that has gone is quietly left out.
        self.extra.retain(|p| p.is_dir());
        // A notebook the notebooks folder already lists through a link is the same notebook,
        // whatever its path is spelt as: it is listed once.
        let listed: Vec<PathBuf> =
            if self.extra.is_empty() { Vec::new() } else { open.iter().filter_map(|(path, _)| std::fs::canonicalize(path).ok()).collect() };
        for path in &self.extra {
            if let Some(info) = tree::read_node(path)
                && info.kind == notecraft_store::NodeKind::Notebook
                && !open.iter().any(|(p, _)| p == path)
                && !listed.contains(path)
            {
                self.links.note(path);
                open.push((path.clone(), info));
            }
        }
        // Then in the order they were dragged into, if they were: a notebook kept elsewhere can
        // go before one in the notebooks folder. The sort is stable, so the rest keep theirs.
        let order = self.notebook_order();
        if !order.is_empty() {
            open.sort_by_key(|(path, _)| order.iter().position(|p| p == path).unwrap_or(usize::MAX));
        }
        self.tree = tree::load_all(open, kept, &mut self.links);
    }

    /// Notes that the command being run changed `folder`, and how much of it is to be read again.
    pub(crate) fn touched(&mut self, folder: &Path, how: Reread) {
        self.touched.told = true;
        self.touched.folders.push((folder.to_path_buf(), how));
    }

    /// Notes that the command being run changed nothing in the tree, beyond what else was noted.
    pub(crate) fn touched_nothing(&mut self) {
        self.touched.told = true;
    }

    /// Notes that the command being run is to show `page`: it is read again, and so is the folder it
    /// is in when the tree does not have it yet, as when another program has just made it.
    pub(crate) fn touched_shown(&mut self, page: &Path) {
        let known = |path: &Path| {
            let mut nodes = self.tree.as_slice();
            while let Some(node) = nodes.iter().find(|n| path.starts_with(&n.path)) {
                if node.path == path {
                    return true;
                }
                nodes = &node.children;
            }
            false
        };
        let nearest = |page: &Path| page.ancestors().find(|path| known(path)).map(|node| (node.to_path_buf(), node == page));
        let mut shown: Vec<(PathBuf, bool)> = nearest(page).into_iter().collect();
        if shown.is_empty() {
            // Its real place is in no notebook: a link to a section above it is.
            match self.places(page) {
                Some(places) => shown.extend(places.iter().filter_map(|place| nearest(place))),
                None => self.touched.all = true,
            }
        }
        self.touched.told = true;
        for (node, itself) in shown {
            self.touched(&node, if itself { Reread::Itself } else { Reread::Children });
        }
    }

    /// Notes that the whole tree is to be loaded after the command being run.
    pub(crate) fn touched_everything(&mut self) {
        self.touched.told = true;
        self.touched.all = true;
    }

    /// Notes that other notebooks are open now, or in another order, and reads what was noted
    /// unless a command is being run, which has it read at its end.
    fn notebooks_changed(&mut self) {
        self.touched.told = true;
        self.touched.notebooks = true;
        if !self.running {
            self.read_touched();
        }
    }

    fn read_touched(&mut self) {
        let touched = std::mem::take(&mut self.touched);
        if touched.all {
            self.refresh();
        } else if touched.notebooks || !touched.folders.is_empty() {
            self.reread(touched.folders, touched.notebooks);
        }
    }

    fn notebook_order(&self) -> Vec<PathBuf> {
        self.settings.get(ORDER_KEY).map(|v| v.split(SEP).map(str::trim).filter(|p| !p.is_empty()).map(PathBuf::from).collect()).unwrap_or_default()
    }

    /// Puts an open notebook just before another, or last: where a drag in the navigation pane
    /// drops it. The order is kept in the settings, not in the notebooks, so notebooks kept in
    /// different folders (one in a synced folder, one in the notebooks folder) can be put in any
    /// order, and nothing in them is written.
    pub fn place_notebook(&mut self, path: &Path, before: Option<&Path>) -> Result<PathBuf, EngineError> {
        let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let path = canon(path);
        let before = before.map(canon);
        let mut order: Vec<PathBuf> = self.tree.iter().map(|n| n.path.clone()).collect();
        if !order.contains(&path) {
            return Err(EngineError::BadParam(format!("{} is not an open notebook", path.display())));
        }
        if before.as_ref().is_some_and(|b| !order.contains(b)) {
            return Err(EngineError::BadParam("a notebook is placed before another open notebook".into()));
        }
        if before.as_ref() == Some(&path) {
            return Ok(path);
        }
        order.retain(|p| *p != path);
        let at = before.as_ref().and_then(|b| order.iter().position(|p| p == b)).unwrap_or(order.len());
        order.insert(at, path.clone());
        let line = order.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>().join(&SEP.to_string());
        self.settings.set(ORDER_KEY, &line)?;
        self.notebooks_changed();
        Ok(path)
    }

    /// Whether the notebooks folder lists this notebook by itself: it lists only the notebooks
    /// directly in it, so one deeper inside (`notebooks/Archive/old`) is opened from elsewhere.
    fn listed_by_root(&self, notebook: &Path) -> bool {
        notebook.parent() == Some(self.root.as_path())
    }

    /// The notebooks opened from outside the notebooks folder.
    pub fn opened_elsewhere(&self) -> &[PathBuf] {
        &self.extra
    }

    /// Opens a notebook that lives outside the notebooks folder, keeping everything that is
    /// already open. Opening one that is already there changes nothing.
    pub fn open_notebook(&mut self, path: &Path) -> Result<PathBuf, EngineError> {
        let path = std::fs::canonicalize(path).map_err(|_| StoreError::NotFound(path.display().to_string()))?;
        if tree::read_node(&path).is_none() {
            let title = tree::folder_name(&path);
            notecraft_store::ops::initialize_notebook(&path, &title, None, &self.settings)?;
        }
        let info = tree::read_node(&path).ok_or_else(|| EngineError::BadParam(format!("{} is not a notebook", path.display())))?;
        if info.kind != notecraft_store::NodeKind::Notebook {
            return Err(EngineError::BadParam(format!("{} is a {}, not a notebook", path.display(), info.kind.label().to_lowercase())));
        }
        // The notebooks folder may already list it through a link (`notebooks/link` pointing at
        // `notebooks/Archive/book`). Then it is that notebook, known by the link's path, which
        // is the path the tree has and the one given back, so callers find it in the tree.
        let alias = if self.listed_by_root(&path) {
            None
        } else {
            std::fs::read_dir(&self.root)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .find(|p| std::fs::canonicalize(p).is_ok_and(|c| c == path))
        };
        if let Some(alias) = &alias {
            if self.extra.contains(&path) {
                self.extra.retain(|p| p != &path);
                self.remember();
            }
            self.closed.retain(|p| p != alias);
        } else if !self.listed_by_root(&path) && !self.extra.contains(&path) {
            self.extra.push(path.clone());
            self.remember();
        }
        self.closed.retain(|p| p != &path);
        self.remember_closed();
        let opened = alias.unwrap_or(path);
        self.touched(&opened, Reread::Below);
        self.notebooks_changed();
        Ok(opened)
    }

    /// Puts a notebook away again. Nothing is deleted.
    pub fn close_notebook(&mut self, path: &Path) -> bool {
        let canon = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if self.listed_by_root(&canon) {
            if self.closed.contains(&canon) || !tree::read_node(&canon).is_some_and(|n| n.kind == notecraft_store::NodeKind::Notebook) {
                return false;
            }
            // Opened from elsewhere before the notebooks folder moved to where it is: it is
            // not opened from elsewhere any more, or refresh would show it again.
            if self.extra.contains(&canon) {
                self.extra.retain(|p| p != &canon);
                self.remember();
            }
            self.closed.push(canon);
            self.remember_closed();
            self.notebooks_changed();
            return true;
        }
        let before = self.extra.len();
        self.extra.retain(|p| p != &canon);
        if self.extra.len() != before {
            self.remember();
            self.notebooks_changed();
            return true;
        }
        false
    }

    fn remember(&self) {
        let line = self.extra.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>().join(&SEP.to_string());
        let _ = self.settings.set(OPEN_KEY, &line);
    }

    fn remember_closed(&self) {
        let line = self.closed.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>().join(&SEP.to_string());
        let _ = self.settings.set(CLOSED_KEY, &line);
    }

    /// The page to show for `path`: the page itself, or the first page inside a notebook,
    /// section group or section. `path` is relative to the notebooks folder or absolute. A
    /// notebook kept somewhere else is opened first, and one that was put away is opened again,
    /// so the window, the command line and an agent all open the same thing the same way.
    pub fn page_to_show(&mut self, path: &str) -> Result<PathBuf, EngineError> {
        let p = Path::new(path);
        let joined = if p.is_absolute() { p.to_path_buf() } else { self.root.join(p) };
        let canon = std::fs::canonicalize(&joined).map_err(|_| StoreError::NotFound(path.to_string()))?;
        let notebook = canon.ancestors().find(|a| tree::read_node(a).is_some_and(|n| n.kind == notecraft_store::NodeKind::Notebook));
        // Opening a notebook kept elsewhere is a host path: automation and
        // headless callers may only show what is already open or in the folder.
        if self.invocation_origin != crate::InvocationOrigin::LocalUi
            && !canon.starts_with(&self.root)
            && !self.extra.iter().any(|n| canon.starts_with(n))
        {
            return Err(EngineError::BadParam("that path is outside the notebooks folder".into()));
        }
        if let Some(notebook) = notebook.map(Path::to_path_buf) {
            let known = self.listed_by_root(&notebook) || self.extra.contains(&notebook);
            if !known || self.closed.contains(&notebook) {
                self.open_notebook(&notebook)?;
            }
        }
        let dir = self.resolve(path)?;
        let node = tree::read_node(&dir).ok_or_else(|| EngineError::BadParam(format!("{path} is not a notebook, section group, section or page")))?;
        let real = first_page(&dir, node.kind).ok_or_else(|| EngineError::BadParam(format!("there is no page in {path} yet")))?;
        // A page whose real place is outside every open notebook is answered with the path as the user wrote it, so it
        // is still inside the notebooks folder for the commands that follow (page.load). A page inside a notebook keeps
        // its real path: a path typed in a different form (such as a Windows short name) would not match the roots.
        let known = |p: &Path| p.starts_with(&self.root) || self.extra.iter().any(|n| p.starts_with(n));
        let written = lexical(&joined);
        if !known(&real)
            && let Ok(rest) = real.strip_prefix(&dir)
        {
            return Ok(written.join(rest));
        }
        Ok(real)
    }

    /// An absolute path or a path relative to the notebooks folder, resolved and
    /// confined to the notebooks folder.
    pub fn resolve(&self, path: &str) -> Result<PathBuf, EngineError> {
        let p = Path::new(path);
        let joined = if p.is_absolute() { p.to_path_buf() } else { self.root.join(p) };
        let canon = std::fs::canonicalize(&joined).map_err(|_| StoreError::NotFound(path.to_string()))?;
        // Inside the notebooks folder as written, or inside a notebook opened from somewhere else. The check
        // reads the path as the user gave it, so a folder linked into a notebook is followed, not refused.
        // The real place is inside the notebooks folder (or an opened notebook): as before.
        if canon.starts_with(&self.root) || self.extra.iter().any(|n| canon.starts_with(n)) {
            return Ok(canon);
        }
        // Otherwise the path as written may still be inside, through a link.
        // A `..` is never taken back lexically: `root/link/../secret` reads as
        // inside, but the link's real parent may be anywhere on the host.
        if joined.components().any(|c| c == std::path::Component::ParentDir) {
            return Err(EngineError::BadParam("that path is outside the notebooks folder".into()));
        }
        let written = lexical(&joined);
        if written.starts_with(lexical(&self.root)) || self.extra.iter().any(|n| written.starts_with(lexical(n))) {
            return Ok(canon);
        }
        Err(EngineError::BadParam("that path is outside the notebooks folder".into()))
    }

    /// Runs a command by id. A panic inside the command becomes `EngineError::Panicked`.
    pub fn run(&mut self, id: &str, params: &Params) -> Result<Output, EngineError> {
        self.run_with_origin(id, params, crate::InvocationOrigin::Headless)
    }

    /// The origin is supplied by trusted native code, never by serialized command parameters.
    pub fn run_with_origin(&mut self, id: &str, params: &Params, origin: crate::InvocationOrigin) -> Result<Output, EngineError> {
        let writer = notecraft_store::coordination::writer(&self.root)?;
        let result = {
            let _write = writer.lock().map_err(|_| StoreError::invalid("the notebook writer is unavailable"))?;
            let previous = std::mem::replace(&mut self.invocation_origin, origin);
            let result = self.run_locked(id, params);
            self.invocation_origin = previous;
            result
        };
        self.after_command(id, result)
    }

    /// Execute against the view's loaded body and return the exact page state after the command.
    /// The check, command and receipt share the same writer lock as background saves.
    pub fn run_with_page<'a>(
        &mut self,
        id: &str,
        params: &Params,
        page: &Path,
        expected: impl Into<notecraft_store::coordination::Expected<'a>>,
    ) -> Result<(Output, Option<notecraft_store::coordination::Snapshot>), EngineError> {
        self.run_with_page_with_origin(id, params, page, expected, crate::InvocationOrigin::Headless)
    }

    pub fn run_with_page_with_origin<'a>(
        &mut self,
        id: &str,
        params: &Params,
        page: &Path,
        expected: impl Into<notecraft_store::coordination::Expected<'a>>,
        origin: crate::InvocationOrigin,
    ) -> Result<(Output, Option<notecraft_store::coordination::Snapshot>), EngineError> {
        let writer = notecraft_store::coordination::writer(&self.root)?;
        let (result, snapshot) = {
            let _write = writer.lock().map_err(|_| StoreError::invalid("the notebook writer is unavailable"))?;
            if !expected.into().is(page)? {
                return Err(StoreError::invalid("This page changed in another window or on disk. Keep your edits as a copy or reload.").into());
            }
            let previous = std::mem::replace(&mut self.invocation_origin, origin);
            let result = self.run_locked(id, params);
            self.invocation_origin = previous;
            let snapshot = result.is_ok().then(|| notecraft_store::coordination::Snapshot::read(page).ok()).flatten();
            (result, snapshot)
        };
        Ok((self.after_command(id, result)?, snapshot))
    }

    /// Runs a command while the writer is held. What it did to the tree is noted, for
    /// `after_command` to read.
    fn run_locked(&mut self, id: &str, params: &Params) -> Result<Output, EngineError> {
        // Host paths are for the person at the machine. Automation (MCP, the
        // control channel) and headless callers stay in the notebooks folder.
        if self.invocation_origin != crate::InvocationOrigin::LocalUi && commands::host_path_command(id, params) {
            return Err(EngineError::BadParam(format!("{id} takes a path outside the notebooks folder and needs the local NoteCraft window")));
        }
        let spec = commands::registry().iter().find(|c| c.id == id).ok_or_else(|| EngineError::UnknownCommand(id.to_string()))?;
        self.touched = Touched::default();
        self.running = true;
        let result = guarded(|| (spec.run)(self, params));
        self.running = false;
        if spec.changes_tree {
            // A command that does not say what it did may have done anything. A
            // tree-changing command is not atomic either: it can write to disk and
            // then fail (or panic), so after a failure the whole tree is read again
            // whatever it said it touched.
            self.touched.all |= !self.touched.told || result.as_ref().map_or(true, |r| r.is_err());
        } else if result.is_ok() {
            // Beyond so many, reading everything again costs less than looking each up.
            const MANY: usize = 1_000;
            if self.given.len() < MANY {
                self.given.extend(["path", "page"].iter().filter_map(|key| params.get(*key).cloned()));
            } else {
                self.given_many = true;
            }
        }
        result?
    }

    /// Reads the tree again as far as the command just run changed it. The writer is not held: a
    /// background save need not wait for the folders to be read.
    fn after_command(&mut self, id: &str, result: Result<Output, EngineError>) -> Result<Output, EngineError> {
        self.read_touched();
        if id == "tree.refresh" && result.is_ok() {
            return Ok(Output::Count(self.tree.iter().map(Node::count).sum()));
        }
        result
    }

    /// Stores bytes (for example a pasted picture or a sticker) as an attachment
    /// of a page. Returns the relative link, `assets/<name>`.
    ///
    /// This is the bytes route beside the `page.attach` command, which copies a
    /// file from disk: command parameters are text, so bytes held in memory
    /// cannot travel through the registry. It goes through the same confinement
    /// and the same writer lock as a command, so the window never writes into a
    /// page's folder behind the engine's back.
    pub fn attach_bytes(&mut self, page: &str, name: &str, bytes: &[u8]) -> Result<String, EngineError> {
        let dir = self.resolve(page)?;
        let writer = notecraft_store::coordination::writer(&self.root)?;
        let _write = writer.lock().map_err(|_| StoreError::invalid("the notebook writer is unavailable"))?;
        guarded(|| notecraft_store::assets::attach_bytes(&dir, name, bytes).map_err(EngineError::from))?
    }
}

/// Runs `f`, turning a panic into an error.
pub(crate) fn guarded<T>(f: impl FnOnce() -> T) -> Result<T, EngineError> {
    catch_unwind(AssertUnwindSafe(f)).map_err(|payload| {
        let msg = payload
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown".into());
        EngineError::Panicked(msg)
    })
}

/// The node at `dir` itself if it is a page, else the first page below it in tree order. Only the
/// folders on the way to it are read.
fn first_page(dir: &Path, kind: notecraft_store::NodeKind) -> Option<PathBuf> {
    if kind == notecraft_store::NodeKind::Page {
        return Some(dir.to_path_buf());
    }
    tree::children(dir).into_iter().find_map(|(child, info)| first_page(&child, info.kind))
}

/// The path without links, also of a folder that is gone: from the nearest folder above it that is
/// there. `None` when there is none, or the path goes back up from a folder that is gone.
fn real_place(path: &Path) -> Option<PathBuf> {
    if let Ok(real) = std::fs::canonicalize(path) {
        return Some(real);
    }
    let name = path.file_name()?;
    Some(real_place(path.parent()?)?.join(name))
}

/// The path with `.` removed and each `..` taken back against the path before it. Nothing is read from
/// the disk, so a link is not followed.
fn lexical(path: &Path) -> PathBuf {
    use std::path::Component;
    // A Windows verbatim prefix (`\?\`) is the same place without it; both forms are compared as one.
    let text = path.to_string_lossy();
    let path = Path::new(text.strip_prefix("\\\\?\\").unwrap_or(&text));
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_the_root_shows_the_notebooks_in_the_new_folder() {
        let t = notecraft_store::testing::TempDir::new("session-set-root");
        let settings = notecraft_store::Settings::at(t.path().join("settings.toml"));
        let first = t.path().join("first");
        let second = t.path().join("second");
        notecraft_store::ops::create_notebook(&second, "Work", None, &settings).expect("second notebook");
        let mut session = Session::new(&first, settings).expect("session");

        session.set_root(&second).expect("change the root");

        assert_eq!(session.root(), std::fs::canonicalize(&second).expect("canonical").as_path());
        assert!(session.tree().iter().any(|n| n.path.ends_with("work")), "the new folder's notebooks are listed");
    }

    #[test]
    fn host_path_commands_need_the_local_window() {
        let t = notecraft_store::testing::TempDir::new("session-host-paths");
        let settings = Settings::at(t.path().join("settings.toml"));
        let mut s = Session::new(&t.path().join("notebooks"), settings).expect("session");
        let file = t.path().join("cal.ics");
        std::fs::write(&file, "BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n").expect("calendar");
        let params = Params::from([("file".to_string(), file.to_string_lossy().into_owned())]);
        for origin in [crate::InvocationOrigin::Automation, crate::InvocationOrigin::Headless] {
            assert!(s.run_with_origin("calendar.events", &params, origin).is_err(), "{origin:?} refused");
        }
        assert!(s.run("calendar.events", &params).is_err(), "the default origin is headless");
        s.run_with_origin("calendar.events", &params, crate::InvocationOrigin::LocalUi).expect("local window may read it");
        // A notebook kept elsewhere cannot be opened by automation either.
        let away = t.path().join("away");
        std::fs::create_dir_all(&away).expect("away");
        let away = away.to_string_lossy().into_owned();
        assert!(s.page_to_show(&away).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_parent_dir_after_a_link_does_not_stay_inside() {
        let t = notecraft_store::testing::TempDir::new("session-parent-dir-link");
        let root = t.path().join("notebooks");
        let outside = t.path().join("outside");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::create_dir_all(outside.join("secret")).expect("outside");
        std::os::unix::fs::symlink(&outside, root.join("link")).expect("link");
        let settings = Settings::at(t.path().join("settings.toml"));
        let s = Session::new(&root, settings).expect("session");
        assert!(s.resolve("link/../outside/secret").is_err());
        assert!(s.resolve("link/secret").is_ok(), "the link itself is the user's own");
    }

    #[test]
    fn a_panic_becomes_an_error() {
        let r: Result<(), EngineError> = guarded(|| panic!("boom"));
        assert!(matches!(r, Err(EngineError::Panicked(m)) if m == "boom"));
        let r: Result<(), EngineError> = guarded(|| panic!("{}", String::from("formatted")));
        assert!(matches!(r, Err(EngineError::Panicked(m)) if m == "formatted"));
        assert_eq!(guarded(|| 7).ok(), Some(7));
    }

    /// A tree-changing command can write to disk and then fail, so the cached tree
    /// is refreshed after a failure too. The notebook made on disk behind the
    /// session's back stands in for such a partial write.
    #[test]
    fn a_failed_tree_changing_command_still_refreshes_the_tree() {
        let t = notecraft_store::testing::TempDir::new("session-failed-refresh");
        let settings = notecraft_store::Settings::at(t.path().join("settings.toml"));
        let root = t.path().join("notebooks");
        let mut session = Session::new(&root, settings).expect("session");
        assert!(session.tree().is_empty(), "nothing is listed yet");

        notecraft_store::ops::create_notebook(&root, "Work", None, &session.settings).expect("notebook on disk");
        assert!(session.tree().is_empty(), "the cached tree has not caught up");

        // notebook.create changes the tree and fails here for want of a name.
        let result = session.run("notebook.create", &crate::commands::Params::new());
        assert!(result.is_err(), "the command failed");
        assert!(session.tree().iter().any(|n| n.path.ends_with("work")), "the tree reflects the disk after the failure");
    }
}
