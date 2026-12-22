#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
//! NoteCraft for Android, the Kotlin app's half in Rust.
//!
//! The app in `mobile-ui/kotlin-android/app` is Kotlin and Jetpack Compose. It reaches NoteCraft
//! through this library, whose Kotlin bindings UniFFI generates at build time
//! (`mobile-ui/kotlin-android/bindgen`). The library is thin on purpose: notebooks, sections and
//! pages are the store's, every action is an engine command (`run`), and a page goes to the app
//! as the shared block model (`blocks`).
//!
//! The folders and the Welcome notebook are the same as the egui shell's (`android/src`): the two
//! modules are compiled into both crates from the same files, so both Android front ends keep
//! notebooks in the same place and install the same Welcome notebook the same way.
//!
//! Nothing here may take the app down: every call returns a [`CoreError`] instead of failing, a
//! panic that escapes the engine is caught ([`guard`]), and a lock left poisoned by one is taken
//! anyway, since the session holds no half-made state between commands.

uniffi::setup_scaffolding!();

pub mod blocks;
pub mod diagram;
pub mod ink;
pub mod math;
pub mod printout;
#[path = "../../../../android/src/storage.rs"]
pub mod storage;
#[path = "../../../../android/src/welcome.rs"]
pub mod welcome;

use notecraft_engine::{Output, Session, output_json, params_from_json};
use notecraft_formats::{boxes, html};
use notecraft_model::PageFormat;
use notecraft_store::links;
use notecraft_store::tree::display_path;
use notecraft_store::{Node, Settings};
use serde_json::{Value, json};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

/// Why a call could not be done, in words for the person using the app. Flat: the Kotlin
/// exception's `message` is this text.
#[derive(Debug, uniffi::Error)]
#[uniffi(flat_error)]
pub enum CoreError {
    Failed(String),
}

impl std::fmt::Display for CoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CoreError::Failed(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for CoreError {}

/// The settings key holding the installed Welcome notebook's manifest. The same key the
/// egui shell uses (`crates/ui-egui/src/app.rs`), in the same settings file, so a Welcome
/// notebook either shell installed can be checked by the other.
const WELCOME_NOTEBOOK_MANIFEST_KEY: &str = "welcome_notebook_manifest";

fn fail(message: impl std::fmt::Display) -> CoreError {
    CoreError::Failed(message.to_string())
}

/// Runs `f`, turning a panic into an error, so a bug is a message and not a closed app.
fn guard<T>(f: impl FnOnce() -> Result<T, CoreError>) -> Result<T, CoreError> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(result) => result,
        Err(payload) => {
            let what =
                payload.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| payload.downcast_ref::<String>().cloned()).unwrap_or_default();
            log::error!("caught a panic in the bridge: {what}");
            Err(fail(format!("NoteCraft hit an internal error and stopped that action: {what}")))
        }
    }
}

fn init_logging() {
    #[cfg(target_os = "android")]
    {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            android_logger::init_once(android_logger::Config::default().with_tag("NoteCraft").with_max_level(log::LevelFilter::Info));
        });
    }
}

/// Whether a page can be written on as blocks: its own text must survive the trip through
/// them. The same test the egui editor makes (`crates/ui-egui/src/pageedit.rs`, `round_trips`):
/// a page with markup the block model does not know stays read only rather than lose it.
pub fn round_trips(format: PageFormat, body: &str) -> bool {
    if format == PageFormat::Html && html::unsupported_tag(body).is_some() {
        return false;
    }
    let (blocks, boxes) = boxes::read(format, body);
    let written = boxes::write(format, &blocks, boxes.as_deref());
    boxes::read(format, &written) == (blocks, boxes)
}

fn node_json(node: &Node) -> Value {
    json!({
        "path": display_path(&node.path),
        "kind": node.info.kind.id(),
        "title": node.info.title,
        "color": node.info.color.map(|c| c.id()),
        "format": node.info.format.map(|f| f.id()),
        "id": node.info.id,
        "readOnly": node.info.read_only,
        "children": Value::Array(node.children.iter().map(node_json).collect()),
    })
}

/// NoteCraft's session for the app: the notebooks folder, the settings and the tree.
#[derive(uniffi::Object)]
pub struct NoteCraftCore {
    session: Mutex<Session>,
    layout: storage::Layout,
}

impl NoteCraftCore {
    fn session(&self) -> MutexGuard<'_, Session> {
        self.session.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The folder of the page at `path`, which must be a page inside the notebooks.
    fn page_dir(&self, path: &str) -> Result<std::path::PathBuf, CoreError> {
        let dir = self.session().resolve(path).map_err(fail)?;
        if notecraft_store::tree::page_file(&dir).is_none() {
            return Err(fail(format!("{path} is not a page")));
        }
        Ok(dir)
    }

    fn command(&self, id: &str, params: &[(&str, &str)]) -> Result<Output, CoreError> {
        let mut map = notecraft_engine::Params::new();
        for (k, v) in params {
            map.insert((*k).to_string(), (*v).to_string());
        }
        self.session().run(id, &map).map_err(fail)
    }
}

#[uniffi::export]
impl NoteCraftCore {
    /// Opens NoteCraft on the app's folders: `internal` is `Context.getFilesDir()`, `external`
    /// is `Context.getExternalFilesDir(null)` when the device has one. The notebooks folder is
    /// made when it is missing.
    #[uniffi::constructor]
    pub fn open(internal: String, external: Option<String>) -> Result<Arc<Self>, CoreError> {
        init_logging();
        guard(|| {
            let layout = storage::layout(Some(Path::new(&internal)), external.as_deref().map(Path::new))
                .ok_or_else(|| fail("Android reported no storage for the app"))?;
            let session = Session::new(&layout.notebooks, Settings::at(&layout.settings))
                .map_err(|e| fail(format!("cannot open the notebooks folder {}: {e}", layout.notebooks.display())))?;
            log::info!("notebooks folder: {}", layout.notebooks.display());
            Ok(Arc::new(NoteCraftCore { session: Mutex::new(session), layout }))
        })
    }

    /// How far the phone's clock is ahead of UTC, in seconds, so the dates written under new
    /// page titles read on the phone's own clock. Timestamps themselves stay in UTC.
    pub fn set_local_offset(&self, seconds: i32) {
        notecraft_model::time::set_local_offset(seconds);
    }

    /// Where the notebooks are kept.
    pub fn notebooks_folder(&self) -> String {
        display_path(&self.layout.notebooks)
    }

    /// The notebooks, as last read: a JSON list of nodes with `path`, `kind`, `title`, `color`,
    /// `format`, `id`, `readOnly` and `children`.
    pub fn tree_json(&self) -> String {
        guard(|| Ok(Value::Array(self.session().tree().iter().map(node_json).collect()).to_string())).unwrap_or_else(|_| "[]".into())
    }

    /// Reads the notebooks again from disk.
    pub fn refresh(&self) {
        let _ = guard(|| {
            self.session().refresh();
            Ok(())
        });
    }

    /// Runs an engine command by id (`docs/commands.md`) with its parameters as a JSON object,
    /// and answers its output as JSON.
    pub fn run(&self, command: String, params_json: String) -> Result<String, CoreError> {
        guard(|| {
            let value: Option<Value> = serde_json::from_str(&params_json).ok();
            let params = params_from_json(value.as_ref());
            let output = self.session().run(&command, &params).map_err(fail)?;
            Ok(output_json(&output).to_string())
        })
    }

    /// A page for the page view, as JSON: `format`, `title`, `hasTitle`, `readOnly` (locked by
    /// its head), `editable` (its text survives the trip through blocks and it is not locked),
    /// `dir`, `body` (its text as read, to hand back as `expected_body`), `blocks`, `boxes` and
    /// `boxesInText` (whether the boxes came from the text, which a save writes back).
    pub fn open_page(&self, path: String) -> Result<String, CoreError> {
        guard(|| {
            let page = match self.command("page.load", &[("path", &path)])? {
                Output::Page(page) => page,
                other => return Err(fail(format!("page.load answered {other:?}"))),
            };
            let (blocks, in_text) = boxes::read(page.format, &page.body);
            let boxes_in_text = in_text.is_some();
            let boxes = match in_text {
                Some(b) => Some(b),
                None => {
                    let dir = self.session().resolve(&path).map_err(fail)?;
                    notecraft_store::page::containers(&dir).ok().filter(|b| !b.is_empty())
                }
            };
            let editable = !page.read_only && round_trips(page.format, &page.body) && blocks::survive_the_app(&blocks);
            Ok(json!({
                "format": page.format.id(),
                "title": page.title,
                "hasTitle": page.has_title,
                "readOnly": page.read_only,
                "editable": editable,
                "dir": page.dir.map(|d| d.id()),
                "body": page.body,
                "blocks": blocks::blocks_to_json(&blocks),
                "boxes": boxes.as_deref().map(blocks::boxes_to_json),
                "boxesInText": boxes_in_text,
            })
            .to_string())
        })
    }

    /// Writes a page's blocks (and its boxes, when it keeps them in its text) back into its own
    /// format, with the tables' looks (`columns`, as `page.columns` takes them) and the
    /// alignment (`justify`, as `page.justify`) when given. `expected_body` is the text the page
    /// had when it was opened or last saved: when someone else changed the page since, nothing
    /// is written and the answer is an error. Answers the page's text as it now reads from
    /// disk, the next save's `expected_body`.
    pub fn save_page(
        &self,
        path: String,
        format: String,
        blocks_json: String,
        boxes_json: String,
        expected_body: String,
        columns: Option<String>,
        justify: Option<String>,
    ) -> Result<String, CoreError> {
        guard(|| {
            let format = PageFormat::parse(&format).map_err(fail)?;
            let blocks =
                blocks::blocks_from_json(&serde_json::from_str(&blocks_json).map_err(|e| fail(format!("the page could not be read back: {e}")))?);
            let boxes = serde_json::from_str::<Value>(&boxes_json).ok().and_then(|v| blocks::boxes_from_json(&v, blocks.len()));
            let body = boxes::write(format, &blocks, boxes.as_deref());
            // Always checked, an empty page too: a page that was empty when opened and has words
            // from elsewhere now is not written over. The tables' looks and the alignment, which
            // go by block, are written in the same save as the blocks they number.
            let mut params = vec![("path", path.as_str()), ("body", body.as_str()), ("expected_body", expected_body.as_str())];
            if let Some(columns) = &columns {
                params.push(("columns", columns.as_str()));
            }
            if let Some(justify) = &justify {
                params.push(("justify", justify.as_str()));
            }
            self.command("page.save", &params)?;
            // The store may tidy the text as it writes (a final line end); what it holds now is
            // what the next save is checked against. The save is done: if reading it back fails,
            // the text as written is the best guess, rather than calling the save a failure.
            match self.command("page.load", &[("path", &path)]) {
                Ok(Output::Page(page)) => Ok(page.body),
                _ => Ok(body),
            }
        })
    }

    /// A page's ink as JSON: `text` (hand it back to [`Self::ink_save`]), `complete` and
    /// `strokes`, each with the `outline` to paint (`ink.rs`).
    pub fn ink_open(&self, path: String) -> Result<String, CoreError> {
        guard(|| Ok(ink::open(&self.page_dir(&path)?).to_string()))
    }

    /// Writes a page's ink from `strokes_json` (a JSON list of strokes), or takes the file away
    /// when the list is empty. `expected` is the file's text as last read or written, `None`
    /// when it had none; a file changed since is not written over. Answers its text now.
    pub fn ink_save(&self, path: String, strokes_json: String, expected: Option<String>) -> Result<Option<String>, CoreError> {
        guard(|| {
            let dir = self.page_dir(&path)?;
            let strokes = serde_json::from_str::<Value>(&strokes_json).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
            ink::save(&dir, &strokes, expected.as_deref()).map_err(fail)
        })
    }

    /// Keeps a printout's pages, pictures the app drew (`pages_json`: their paths as a JSON
    /// list, in order), in the page's folder as the printout of its file `link`, under the
    /// desktop's names. Answers their links as a JSON list.
    pub fn printout_store(&self, path: String, link: String, pages_json: String) -> Result<String, CoreError> {
        guard(|| {
            let dir = self.page_dir(&path)?;
            let pages: Vec<std::path::PathBuf> = serde_json::from_str::<Vec<String>>(&pages_json)
                .map_err(|e| fail(format!("not a list of pictures: {e}")))?
                .into_iter()
                .map(Into::into)
                .collect();
            printout::store(&dir, &link, &pages).map(|links| json!(links).to_string()).map_err(fail)
        })
    }

    /// A stroke as the pen lifts (JSON in, JSON out): settled and with its outline, or `null`.
    pub fn ink_stroke(&self, stroke_json: String) -> String {
        guard(|| Ok(ink::finished(&stroke_json).to_string())).unwrap_or_else(|_| "null".into())
    }

    /// A Mermaid diagram drawn in `palette_json`'s colours (CSS colours by the desktop's
    /// palette fields) at `scale` pixels a point, as PNG bytes.
    pub fn diagram_png(&self, source: String, palette_json: String, scale: f32) -> Result<Vec<u8>, CoreError> {
        guard(|| diagram::png(&source, &diagram::palette(&palette_json), scale).map_err(fail))
    }

    /// A drawing's picture (an SVG file the app found in the page's folder) at `scale` pixels a
    /// point, as PNG bytes.
    pub fn drawing_png(&self, path: String, scale: f32) -> Result<Vec<u8>, CoreError> {
        guard(|| diagram::file_png(std::path::Path::new(&path), scale).map_err(fail))
    }

    /// A formula typeset for the app to draw (JSON in pixels at `size` to the em; `display`
    /// for a display equation), or `null` when it can't be.
    pub fn math_layout(&self, tex: String, size: f32, display: bool) -> String {
        guard(|| Ok(math::layout(&tex, size, display))).unwrap_or_else(|_| "null".into())
    }

    /// Whether the unpacked Welcome notebook payload is there for this app `version`.
    pub fn welcome_payload_current(&self, version: String) -> bool {
        welcome::is_current(&self.layout.payload, &version)
    }

    /// Unpacks the Welcome notebook payload (the APK's asset, copied to `archive_path`) into the
    /// app's own storage, unless this `version`'s is already there. Answers whether it unpacked.
    pub fn refresh_welcome(&self, archive_path: String, version: String) -> Result<bool, CoreError> {
        guard(|| {
            let file = std::fs::File::open(&archive_path).map_err(|e| fail(format!("cannot read the Welcome notebook asset: {e}")))?;
            welcome::refresh(std::io::BufReader::new(file), &self.layout.payload, &version)
                .map_err(|e| fail(format!("the Welcome notebook could not be unpacked: {e}")))
        })
    }

    /// Copies the Welcome notebook in `format` (`html` or `cmgfm`) into the notebooks folder, as
    /// the desktop's first-use wizard does, and reads the tree again. Answers its path.
    ///
    /// An installed Welcome notebook is replaced only when it still matches the manifest
    /// recorded when it was installed (the same `welcome_notebook_manifest` setting the
    /// egui shell records, in the same settings file). A copy that was changed, or that
    /// was never recorded, is kept as it is and the call answers an error saying so:
    /// adding Welcome again must never delete a page someone wrote in it. A successful
    /// install records the new manifest, so the next one can be checked the same way.
    pub fn install_welcome(&self, format: String) -> Result<String, CoreError> {
        guard(|| {
            let destination = self.layout.notebooks.join(welcome::NOTEBOOK_NAME);
            let installed = if std::fs::symlink_metadata(&destination).is_ok() {
                let recorded = self.session().settings.get(WELCOME_NOTEBOOK_MANIFEST_KEY).filter(|manifest| !manifest.trim().is_empty());
                let Some(recorded) = recorded else {
                    return Err(fail(
                        "the Welcome notebook is already in the notebooks folder and NoteCraft cannot tell whether it was changed, so it was kept as it is. \
                         Rename or remove that folder first if you want a fresh copy",
                    ));
                };
                match notecraft_setup::install_edition_if_unchanged(&self.layout.payload, &self.layout.notebooks, &format, &recorded)
                    .map_err(|e| fail(format!("the Welcome notebook could not be installed: {e}")))?
                {
                    Some(path) => path,
                    None => {
                        return Err(fail(
                            "the Welcome notebook was changed since it was installed, so it was kept as it is. \
                             Rename or remove that folder first if you want a fresh copy",
                        ));
                    }
                }
            } else {
                notecraft_setup::install_edition(&self.layout.payload, &self.layout.notebooks, &format)
                    .map_err(|e| fail(format!("the Welcome notebook could not be installed: {e}")))?
            };
            // Best-effort, as on the desktop: a failed record leaves the notebook
            // unrecorded, and the next install keeps it instead of replacing it.
            match notecraft_store::tree_manifest(&installed) {
                Ok(manifest) => {
                    if let Err(error) = self.session().settings.set(WELCOME_NOTEBOOK_MANIFEST_KEY, &manifest) {
                        log::warn!("could not record the Welcome notebook manifest: {error}");
                    }
                }
                Err(error) => log::warn!("could not record the Welcome notebook manifest: {error}"),
            }
            self.session().refresh();
            Ok(display_path(&installed))
        })
    }

    /// A link to the page, section or notebook at `path`, as the desktop's Copy Link to Page
    /// writes one (`notecraft:/notebook/section/page?id=…`), for Send > Link. Empty when `path`
    /// is not inside the open notebooks.
    pub fn link_to(&self, path: String) -> String {
        guard(|| {
            let s = self.session();
            // Resolved as the engine resolves paths, so it reads the same as the roots do.
            let dir = s.resolve(&path).map_err(fail)?;
            Ok(links::page_uri(&roots(&s), &dir).unwrap_or_default())
        })
        .unwrap_or_default()
    }

    /// Where a `notecraft:` link leads: the path of the notebook, section or page it names, found
    /// by its id when the page has moved. Nothing for any other link, or one naming nothing in
    /// the open notebooks.
    pub fn follow_link(&self, link: String) -> Option<String> {
        guard(|| {
            let link = link.trim();
            if !link.get(..links::SCHEME.len()).is_some_and(|head| head.eq_ignore_ascii_case(links::SCHEME)) {
                return Ok(None);
            }
            let s = self.session();
            Ok(match links::resolve_in(&roots(&s), s.root(), link) {
                links::Link::Node(dir) => Some(display_path(&dir)),
                _ => None,
            })
        })
        .unwrap_or(None)
    }

    /// Where `href`, a link on the page at `page`, leads, for the page's Open Link: read as the
    /// desktop reads it, so a relative link is taken from the page's own folder and none may
    /// leave the open notebooks.
    pub fn resolve_link(&self, page: String, href: String) -> LinkTarget {
        guard(|| {
            let s = self.session();
            let dir = s.resolve(&page).map_err(fail)?;
            Ok(match links::resolve_in(&roots(&s), &dir, &href) {
                links::Link::Web(url) => LinkTarget::Web { url },
                links::Link::Node(dir) => LinkTarget::Node { path: display_path(&dir) },
                links::Link::File(file) => LinkTarget::File { path: display_path(&file) },
                links::Link::Missing(_) => LinkTarget::Missing,
                links::Link::Outside => LinkTarget::Outside,
            })
        })
        .unwrap_or(LinkTarget::Outside)
    }
}

/// Where a link on a page leads.
#[derive(uniffi::Enum, Debug, Clone, PartialEq, Eq)]
pub enum LinkTarget {
    /// A web address, or another scheme an app on the phone handles (`mailto:`).
    Web { url: String },
    /// A notebook, section group, section or page, by its path.
    Node { path: String },
    /// A file in a notebook (an attachment, a recording), by its path.
    File { path: String },
    /// A place in the notebooks with nothing there.
    Missing,
    /// Somewhere outside the open notebooks, which a link may not reach.
    Outside,
}

/// Every folder a notebook is open from: the notebooks folder, and notebooks opened from elsewhere.
fn roots(s: &Session) -> Vec<std::path::PathBuf> {
    std::iter::once(s.root().to_path_buf()).chain(s.opened_elsewhere().iter().cloned()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_store::testing::TempDir;

    fn core(t: &TempDir) -> Arc<NoteCraftCore> {
        let internal = t.path().join("internal");
        let external = t.path().join("external");
        NoteCraftCore::open(internal.to_string_lossy().into_owned(), Some(external.to_string_lossy().into_owned())).expect("open")
    }

    fn page_of(tree: &Value) -> String {
        // notebook -> section -> page
        tree[0]["children"][0]["children"][0]["path"].as_str().expect("a page").to_string()
    }

    #[test]
    fn a_new_notebook_appears_in_the_tree_with_a_section_and_a_page() {
        let t = TempDir::new("bridge-tree");
        let core = core(&t);
        assert_eq!(core.tree_json(), "[]");
        let made: Value = serde_json::from_str(&core.run("notebook.create".into(), r#"{"name": "Work"}"#.into()).expect("create")).expect("json");
        // Compared as resolved paths: a temporary folder can be named in its short form (Windows
        // runners give `RUNNER~1`) while the engine reports the long one.
        let resolved = |p: &str| std::fs::canonicalize(p).expect("an existing folder");
        let made_path = made.as_str().expect("a path");
        assert_eq!(resolved(made_path).parent(), Some(resolved(&core.notebooks_folder()).as_path()), "the new notebook's path: {made}");
        let tree: Value = serde_json::from_str(&core.tree_json()).expect("json");
        assert_eq!(tree[0]["kind"], "notebook");
        assert_eq!(tree[0]["title"], "Work");
        assert_eq!(tree[0]["children"][0]["kind"], "section");
        assert_eq!(tree[0]["children"][0]["children"][0]["kind"], "page");
        assert!(core.notebooks_folder().ends_with("NoteCraft"), "{}", core.notebooks_folder());
    }

    #[test]
    fn a_page_opens_as_blocks_and_saves_back_in_both_formats() {
        for format in ["html", "cmgfm"] {
            let t = TempDir::new(&format!("bridge-page-{format}"));
            let core = core(&t);
            core.run("notebook.create".into(), json!({"name": "Notes", "format": format}).to_string()).expect("create");
            let page = page_of(&serde_json::from_str(&core.tree_json()).expect("json"));
            let opened: Value = serde_json::from_str(&core.open_page(page.clone()).expect("open")).expect("json");
            assert_eq!(opened["format"], format);
            assert_eq!(opened["editable"], true, "a page NoteCraft wrote can be edited: {opened}");

            let mut blocks = opened["blocks"].as_array().cloned().unwrap_or_default();
            blocks.push(json!({"t": "heading", "level": 2, "spans": [{"text": "Plan"}]}));
            blocks.push(json!({"t": "paragraph", "spans": [{"text": "Buy "}, {"text": "milk", "b": true}]}));
            let body = opened["body"].as_str().expect("body").to_string();
            let written = core
                .save_page(page.clone(), format.into(), Value::Array(blocks).to_string(), opened["boxes"].to_string(), body.clone(), None, None)
                .expect("save");

            let again: Value = serde_json::from_str(&core.open_page(page.clone()).expect("reopen")).expect("json");
            assert_eq!(again["body"].as_str(), Some(written.as_str()));
            let text = again["blocks"].to_string();
            assert!(text.contains("Plan") && text.contains("milk"), "{text}");

            // A save against the text the page had before is refused: someone changed it since.
            let stale = core.save_page(page, format.into(), "[]".into(), "null".into(), body, None, None);
            assert!(stale.is_err(), "a stale save must not overwrite the page");
        }
    }

    /// An empty page's save is checked too, and the tables' looks and the alignment are written
    /// in the same save as the blocks they number.
    #[test]
    fn an_empty_page_is_checked_and_the_looks_go_with_the_words() {
        let t = TempDir::new("bridge-empty-save");
        let core = core(&t);
        core.run("notebook.create".into(), json!({"name": "Notes", "format": "html"}).to_string()).expect("create");
        let page = page_of(&serde_json::from_str(&core.tree_json()).expect("json"));
        let opened: Value = serde_json::from_str(&core.open_page(page.clone()).expect("open")).expect("json");
        let empty = core
            .save_page(page.clone(), "html".into(), "[]".into(), "null".into(), opened["body"].as_str().expect("body").into(), None, None)
            .expect("empty");
        // words from elsewhere arrive on the empty page: a save against the empty text is refused
        let elsewhere = r#"[{"t": "paragraph", "spans": [{"text": "from the desktop"}]}]"#;
        core.save_page(page.clone(), "html".into(), elsewhere.into(), "null".into(), empty.clone(), None, None).expect("elsewhere");
        assert!(
            core.save_page(page.clone(), "html".into(), "[]".into(), "null".into(), empty, None, None).is_err(),
            "an empty page's save is checked"
        );
        // a table and a centred line, with their looks, in one save
        let now: Value = serde_json::from_str(&core.open_page(page.clone()).expect("open")).expect("json");
        let blocks = r#"[{"t": "paragraph", "spans": [{"text": "Middle"}]}, {"t": "table", "head": [[{"text": "A"}]], "rows": [[[{"text": "1"}]]]}]"#;
        core.save_page(
            page.clone(),
            "html".into(),
            blocks.into(),
            "null".into(),
            now["body"].as_str().expect("body").into(),
            Some("1:!".into()),
            Some("0:center".into()),
        )
        .expect("save with looks");
        let columns = core.run("page.columns".into(), json!({"path": page}).to_string()).expect("columns");
        let justify = core.run("page.justify".into(), json!({"path": page}).to_string()).expect("justify");
        assert!(columns.contains("1:!"), "{columns}");
        assert!(justify.contains("0:center"), "{justify}");
    }

    #[test]
    fn a_page_with_markup_the_blocks_cannot_hold_is_read_only() {
        assert!(round_trips(PageFormat::Html, "<p>plain</p>"));
        assert!(!round_trips(PageFormat::Html, "<p>x</p><video src=\"a.mp4\"></video>"));
    }

    #[test]
    fn what_the_phone_writes_stays_editable() {
        // Each mark the phone's ribbon can put on a line, alone and together.
        for body in [
            "<p><b>Bread</b></p>",
            "<ul>
<li>&#9745; Bread</li>
</ul>",
            "<p><span style=\"color: #ff0000\">Red</span></p>",
            "<p><span style=\"color: #ff0000\"><b>Bread</b></span></p>",
            "<ul>
<li>&#9745; <span style=\"color: #ff0000\"><b>Bread</b></span></li>
</ul>",
        ] {
            assert!(round_trips(PageFormat::Html, body), "{body}");
        }
    }

    #[test]
    fn bad_input_is_an_error_not_a_crash() {
        let t = TempDir::new("bridge-bad");
        let core = core(&t);
        assert!(core.run("no.such.command".into(), "{}".into()).is_err());
        assert!(core.run("page.load".into(), "not json".into()).is_err());
        assert!(core.open_page("../../outside".into()).is_err());
        assert!(core.save_page("nowhere".into(), "html".into(), "[]".into(), "null".into(), String::new(), None, None).is_err());
        assert!(core.save_page("nowhere".into(), "docx".into(), "[]".into(), "null".into(), String::new(), None, None).is_err());
        assert!(core.refresh_welcome(t.path().join("missing.zip").to_string_lossy().into_owned(), "1".into()).is_err());
        assert!(core.install_welcome("html".into()).is_err(), "nothing unpacked yet");
    }

    #[test]
    fn a_link_to_a_page_leads_back_to_it() {
        let t = TempDir::new("bridge-link");
        let core = core(&t);
        core.run("notebook.create".into(), r#"{"name": "Work"}"#.into()).expect("create");
        let page = page_of(&serde_json::from_str(&core.tree_json()).expect("json"));
        let link = core.link_to(page.clone());
        assert!(link.starts_with("notecraft:/") && link.contains("?id="), "{link}");
        assert_eq!(core.follow_link(link.clone()), Some(page.clone()));
        assert_eq!(core.follow_link(format!("  {}  ", link.replacen("notecraft:", "NOTECRAFT:", 1))), Some(page), "the scheme in any case");
        assert_eq!(core.follow_link("https://example.com/".into()), None);
        assert_eq!(core.follow_link("notecraft:/nowhere/at/all".into()), None);
        assert_eq!(core.follow_link(String::new()), None);
        assert_eq!(core.link_to(t.path().join("outside").to_string_lossy().into_owned()), "");
    }

    #[test]
    fn a_link_on_a_page_resolves_from_its_folder() {
        let t = TempDir::new("bridge-resolve-link");
        let core = core(&t);
        core.run("notebook.create".into(), r#"{"name": "Work"}"#.into()).expect("create");
        let tree: Value = serde_json::from_str(&core.tree_json()).expect("json");
        let section = tree[0]["children"][0]["path"].as_str().expect("a section").to_string();
        let page = page_of(&tree);
        std::fs::write(std::path::Path::new(&page).join("notes.txt"), "x").expect("file");
        let resolve = |href: &str| core.resolve_link(page.clone(), href.into());
        assert_eq!(resolve("https://example.com/a"), LinkTarget::Web { url: "https://example.com/a".into() });
        assert_eq!(resolve(".."), LinkTarget::Node { path: section }, "the page's section, as the tree names it");
        assert_eq!(resolve(&core.link_to(page.clone())), LinkTarget::Node { path: page.clone() }, "a link of our own");
        assert!(matches!(resolve("notes.txt"), LinkTarget::File { path } if path.ends_with("notes.txt")));
        assert_eq!(resolve("assets/gone.png"), LinkTarget::Missing);
        assert_eq!(resolve("../../../../../../elsewhere"), LinkTarget::Outside);
        assert_eq!(resolve("file:///etc/hosts"), LinkTarget::Outside);
        assert_eq!(
            core.resolve_link(t.path().join("nowhere").to_string_lossy().into_owned(), "x".into()),
            LinkTarget::Outside,
            "a page outside the notebooks"
        );
    }

    /// The smallest Welcome payload the setup code accepts, as a zip in `t`, unpacked
    /// into `core`'s payload folder. Answers nothing; the payload is then current.
    fn unpack_welcome_payload(t: &TempDir, core: &Arc<NoteCraftCore>) {
        let archive = t.path().join("welcome.zip");
        {
            let file = std::fs::File::create(&archive).expect("zip");
            let mut zip = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default();
            // The smallest payload the setup code accepts: each edition's notebook file, its
            // start page and a folder for each language the repository's Welcome notebook has
            // (read from it, so a language added there is added here too).
            let demo = Path::new(env!("CARGO_MANIFEST_DIR"))
                .ancestors()
                .map(|dir| dir.join("docs/demo/DemoNotebook/html"))
                .find(|dir| dir.is_dir())
                .expect("the repository's Welcome notebook");
            let mut languages: Vec<String> = std::fs::read_dir(&demo)
                .expect("Welcome notebook")
                .filter_map(|entry| entry.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
                .filter(|name| name.split_once('-').is_some_and(|(n, _)| n.parse::<u32>().is_ok_and(|n| n >= 10)))
                .collect();
            languages.sort();
            assert!(languages.len() >= 14, "{languages:?}");
            for (format, page) in [("html", "index.html"), ("cmgfm", "index.md")] {
                use std::io::Write;
                let mut entries =
                    vec![("_node.toml".to_string(), "kind = \"notebook\"\ntitle = \"Welcome\"\n"), (format!("00-start/welcome/{page}"), "Welcome\n")];
                for folder in &languages {
                    entries.push((format!("{folder}/_node.toml"), "kind = \"section\"\ntitle = \"Language\"\n"));
                }
                for (name, text) in entries {
                    zip.start_file(format!("{format}/{name}"), options).expect("entry");
                    zip.write_all(text.as_bytes()).expect("write");
                }
            }
            zip.finish().expect("finish");
        }
        assert!(!core.welcome_payload_current("1.0".into()));
        assert!(core.refresh_welcome(archive.to_string_lossy().into_owned(), "1.0".into()).expect("unpack"));
        assert!(core.welcome_payload_current("1.0".into()));
        assert!(!core.refresh_welcome(archive.to_string_lossy().into_owned(), "1.0".into()).expect("again"), "once per version");
    }

    #[test]
    fn the_welcome_notebook_unpacks_and_installs() {
        let t = TempDir::new("bridge-welcome");
        let core = core(&t);
        unpack_welcome_payload(&t, &core);
        let installed = core.install_welcome("html".into()).expect("install");
        assert!(installed.ends_with(welcome::NOTEBOOK_NAME), "{installed}");
    }

    #[test]
    fn adding_welcome_again_never_replaces_a_changed_copy() {
        let t = TempDir::new("bridge-welcome-changed");
        let core = core(&t);
        unpack_welcome_payload(&t, &core);
        let installed = core.install_welcome("html".into()).expect("install");
        assert!(installed.ends_with(welcome::NOTEBOOK_NAME), "{installed}");
        // Untouched, the other edition replaces it: the manifest was recorded.
        let installed = core.install_welcome("cmgfm".into()).expect("replace an untouched copy");
        assert!(std::path::Path::new(&installed).join("00-start/welcome/index.md").is_file(), "{installed}");
        // A page of the person's own inside it: adding Welcome again keeps it.
        let mine = std::path::Path::new(&installed).join("my-page.txt");
        std::fs::write(&mine, "mine").expect("add a file");
        let refused = core.install_welcome("html".into());
        assert!(refused.is_err(), "a changed Welcome notebook is not replaced");
        assert_eq!(std::fs::read_to_string(&mine).expect("the file survives"), "mine");
    }

    #[test]
    fn adding_welcome_keeps_a_copy_that_was_never_recorded() {
        let t = TempDir::new("bridge-welcome-unrecorded");
        let core = core(&t);
        unpack_welcome_payload(&t, &core);
        // A Welcome folder that arrived some other way, with a page in it and no
        // manifest recorded: NoteCraft cannot tell whether it was changed.
        let existing = std::path::Path::new(&core.notebooks_folder()).join(welcome::NOTEBOOK_NAME);
        std::fs::create_dir_all(&existing).expect("make the folder");
        std::fs::write(existing.join("my-page.txt"), "mine").expect("add a file");
        assert!(core.install_welcome("html".into()).is_err(), "an unrecorded copy is not replaced");
        assert_eq!(std::fs::read_to_string(existing.join("my-page.txt")).expect("the file survives"), "mine");
    }

    #[test]
    fn the_kotlin_manifest_keeps_notebooks_out_of_backup_and_asks_on_uninstall() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../app/src/main/AndroidManifest.xml");
        let text = std::fs::read_to_string(&manifest).expect("the Kotlin AndroidManifest.xml");
        assert!(text.contains("android:allowBackup=\"false\""), "notebooks stay out of Auto Backup");
        assert!(text.contains("android:hasFragileUserData=\"true\""), "uninstall asks whether to keep the notebooks");
    }
}
