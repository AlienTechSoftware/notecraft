use crate::commands::{self, Output, Params};
use crate::error::EngineError;
use notecraft_store::tree::{self, Node};
use notecraft_store::{Settings, StoreError};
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
    /// The content explicitly prepared for review; writes always use this exact snapshot.
    pub(crate) export: Option<notecraft_store::export::Prepared>,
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
            tree: Vec::new(),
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

    pub fn refresh(&mut self) {
        self.tree = tree::load_notebooks(&self.root);
        self.closed.retain(|p| p.is_dir());
        self.tree.retain(|n| !self.closed.contains(&n.path));
        // The notebooks opened from elsewhere, in the order they were opened, after the
        // ones in the notebooks folder. A folder that has gone is quietly left out.
        self.extra.retain(|p| p.is_dir());
        // A notebook the notebooks folder already lists through a link is the same notebook,
        // whatever its path is spelt as: it is listed once.
        let listed: Vec<PathBuf> =
            if self.extra.is_empty() { Vec::new() } else { self.tree.iter().filter_map(|n| std::fs::canonicalize(&n.path).ok()).collect() };
        for path in &self.extra {
            if let Some(node) = tree::load_tree(path)
                && node.info.kind == notecraft_store::NodeKind::Notebook
                && !self.tree.iter().any(|n| n.path == node.path)
                && !listed.contains(path)
            {
                self.tree.push(node);
            }
        }
        // Then in the order they were dragged into, if they were: a notebook kept elsewhere can
        // go before one in the notebooks folder. The sort is stable, so the rest keep theirs.
        let order = self.notebook_order();
        if !order.is_empty() {
            self.tree.sort_by_key(|n| order.iter().position(|p| *p == n.path).unwrap_or(usize::MAX));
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
        self.refresh();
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
        self.refresh();
        Ok(alias.unwrap_or(path))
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
            self.refresh();
            return true;
        }
        let before = self.extra.len();
        self.extra.retain(|p| p != &canon);
        if self.extra.len() != before {
            self.remember();
            self.refresh();
            return true;
        }
        false
    }

    /// A node was renamed on disk (issue #1093): where the session remembers a
    /// notebook by its folder, it remembers the new folder. The tree itself is
    /// refreshed by the command that renamed it.
    pub(crate) fn note_renamed(&mut self, from: &Path, to: &Path) {
        if from == to {
            return;
        }
        let remap = |p: &PathBuf| p.strip_prefix(from).map_or_else(|_| p.clone(), |rest| to.join(rest));
        let mut changed = false;
        for list in [&mut self.extra, &mut self.closed] {
            for path in list.iter_mut() {
                let moved = remap(path);
                changed |= moved != *path;
                *path = moved;
            }
        }
        if changed {
            self.remember();
            self.remember_closed();
        }
        let order = self.notebook_order();
        if order.iter().any(|p| p.starts_with(from)) {
            let line = order.iter().map(|p| remap(p).to_string_lossy().into_owned()).collect::<Vec<_>>().join(&SEP.to_string());
            let _ = self.settings.set(ORDER_KEY, &line);
        }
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
        if let Some(notebook) = notebook.map(Path::to_path_buf) {
            let known = self.listed_by_root(&notebook) || self.extra.contains(&notebook);
            if !known || self.closed.contains(&notebook) {
                self.open_notebook(&notebook)?;
            }
        }
        let dir = self.resolve(path)?;
        let node = tree::load_tree(&dir).ok_or_else(|| EngineError::BadParam(format!("{path} is not a notebook, section group, section or page")))?;
        let real = first_page(&node).ok_or_else(|| EngineError::BadParam(format!("there is no page in {path} yet")))?;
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
        let _write = writer.lock().map_err(|_| StoreError::invalid("the notebook writer is unavailable"))?;
        let previous = std::mem::replace(&mut self.invocation_origin, origin);
        let result = self.run_locked(id, params);
        self.invocation_origin = previous;
        result
    }

    /// Execute against the view's loaded body and return the exact page state after the command.
    /// The check, command and receipt share the same writer lock as background saves.
    pub fn run_with_page(
        &mut self,
        id: &str,
        params: &Params,
        page: &Path,
        expected: &str,
    ) -> Result<(Output, Option<notecraft_store::coordination::Snapshot>), EngineError> {
        let writer = notecraft_store::coordination::writer(&self.root)?;
        let _write = writer.lock().map_err(|_| StoreError::invalid("the notebook writer is unavailable"))?;
        if notecraft_store::page::load_page(page)?.body != expected {
            return Err(StoreError::invalid("This page changed in another window or on disk. Keep your edits as a copy or reload.").into());
        }
        // Where a rename would move this page from, read before it runs: only
        // node.title relocating the supplied page (or a folder above it) moves
        // the receipt; any other command answering with a path did not.
        let renamed_from = (id == "node.title").then(|| params.get("path")).flatten().and_then(|path| self.resolve(path).ok());
        // The page in the same canonical form resolve answers in, read before
        // the move: supplied through a link, its written spelling would never
        // strip the canonical rename source.
        let page_from = std::fs::canonicalize(page).unwrap_or_else(|_| page.to_path_buf());
        let output = self.run_locked(id, params)?;
        let at = match (&output, &renamed_from) {
            // Not under the renamed folder in canonical form: only its alias
            // moved, so the canonical page is still where it was. The written
            // spelling may name the removed alias and read nothing.
            (Output::Path(moved), Some(from)) => page_from
                .strip_prefix(from)
                .map_or_else(|_| if page_from.is_dir() { page_from.clone() } else { page.to_path_buf() }, |rest| moved.join(rest)),
            _ => page.to_path_buf(),
        };
        let snapshot = notecraft_store::coordination::Snapshot::read(&at).ok();
        Ok((output, snapshot))
    }

    fn run_locked(&mut self, id: &str, params: &Params) -> Result<Output, EngineError> {
        let spec = commands::registry().iter().find(|c| c.id == id).ok_or_else(|| EngineError::UnknownCommand(id.to_string()))?;
        let result = guarded(|| (spec.run)(self, params))?;
        if spec.changes_tree && result.is_ok() {
            self.refresh();
        }
        result
    }

    /// Stores bytes (for example a pasted picture) as an attachment of a page.
    /// Returns the relative link, `assets/<name>`.
    pub fn attach_bytes(&mut self, page: &str, name: &str, bytes: &[u8]) -> Result<String, EngineError> {
        let dir = self.resolve(page)?;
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

/// The node itself if it is a page, else the first page below it in tree order.
fn first_page(n: &Node) -> Option<PathBuf> {
    if n.info.kind == notecraft_store::NodeKind::Page {
        return Some(n.path.clone());
    }
    n.children.iter().find_map(first_page)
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
    fn a_panic_becomes_an_error() {
        let r: Result<(), EngineError> = guarded(|| panic!("boom"));
        assert!(matches!(r, Err(EngineError::Panicked(m)) if m == "boom"));
        let r: Result<(), EngineError> = guarded(|| panic!("{}", String::from("formatted")));
        assert!(matches!(r, Err(EngineError::Panicked(m)) if m == "formatted"));
        assert_eq!(guarded(|| 7).ok(), Some(7));
    }
}
