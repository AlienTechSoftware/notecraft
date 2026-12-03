//! The code view's preview of a PDF or Office attachment (issue #305): its pages as they are
//! laid out, rendered off the window's thread by the same renderer as Insert > Printout.
//!
//! The attachment is only read. A PDF is drawn as it is; a DOCX, XLSX or PPTX is first turned
//! into a PDF by LibreOffice in a folder of its own, which goes when the preview does. A preview
//! renders at most [`MOST_PAGES`] pages and can be stopped at any time; a document that cannot be
//! read, or an Office document with no LibreOffice to read it, says why, and the text view and
//! Open with the Associated App are still there.

use crate::printout::{self, Rendered};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex};

/// The most pages a preview renders; a longer document says how many more it has.
pub const MOST_PAGES: usize = 200;
/// The smallest and largest zoom, as a share of the view's width.
pub const ZOOM_RANGE: (f32, f32) = (0.25, 4.0);

/// What a preview is doing.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// Rendering: so many pages done, of so many (0 of 0 while an Office document is converted).
    Rendering(usize, usize),
    /// Every page that will be shown is rendered.
    Ready,
    /// Stopped by the person before it was done.
    Cancelled,
    /// It could not be rendered, and why.
    Failed(String),
}

enum News {
    Pages(usize, usize),
    Done(Result<Rendered, String>),
}

/// Sets the cancel flag when the last copy of a preview goes, so a render nobody will look at
/// stops instead of running on.
struct StopWhenDropped(Arc<AtomicBool>);

impl Drop for StopWhenDropped {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

/// Keep only the current page in the image loaders. Release its URI when the last
/// state holding it switches pages, replaces the preview, or drops the view.
struct ShownPage {
    index: usize,
    uri: String,
    bytes: egui::load::Bytes,
    ctx: egui::Context,
}

impl Drop for ShownPage {
    fn drop(&mut self) {
        self.ctx.forget_image(&self.uri);
    }
}

/// A preview of one attachment.
#[derive(Clone)]
pub struct Preview {
    /// The attachment's name in the page folder, and its size and change time when the preview
    /// began: a changed file is previewed again.
    pub name: String,
    pub stamp: Option<(u64, std::time::SystemTime)>,
    pub status: Status,
    /// The page shown, from 0.
    pub page: usize,
    /// The zoom, as a share of the view's width: 1 fits the page to the width.
    pub zoom: f32,
    rendered: Option<Arc<Rendered>>,
    news: Option<Arc<Mutex<Receiver<News>>>>,
    cancel: Arc<AtomicBool>,
    _guard: Arc<StopWhenDropped>,
    /// The bytes of the page shown, read once rather than every frame.
    shown: Option<Arc<ShownPage>>,
}

impl std::fmt::Debug for Preview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Preview").field("name", &self.name).field("status", &self.status).field("page", &self.page).field("zoom", &self.zoom).finish()
    }
}

/// The size and change time of `path`, to tell when it changes.
pub fn stamp(path: &Path) -> Option<(u64, std::time::SystemTime)> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()?))
}

impl Preview {
    /// Starts rendering `path`, whose name in the page folder is `name`.
    pub fn start(name: &str, path: &Path) -> Preview {
        let cancel = Arc::new(AtomicBool::new(false));
        let mut preview = Preview {
            name: name.to_string(),
            stamp: stamp(path),
            status: Status::Rendering(0, 0),
            page: 0,
            zoom: 1.0,
            rendered: None,
            news: None,
            cancel: cancel.clone(),
            _guard: Arc::new(StopWhenDropped(cancel.clone())),
            shown: None,
        };
        if !path.is_file() {
            preview.status = Status::Failed(crate::tl_id!("ui.preview_missing_file").to_string());
            return preview;
        }
        let (tell, news) = channel();
        let source: PathBuf = path.to_path_buf();
        let spawned = std::thread::Builder::new().name("notecraft-preview".into()).spawn(move || {
            let progress = Mutex::new(tell.clone());
            let done = printout::render_bounded(
                &source,
                &|done, total| {
                    if let Ok(tell) = progress.lock() {
                        let _ = tell.send(News::Pages(done, total));
                    }
                },
                &cancel,
                Some(MOST_PAGES),
            );
            let _ = tell.send(News::Done(done));
        });
        match spawned {
            Ok(_) => preview.news = Some(Arc::new(Mutex::new(news))),
            Err(e) => preview.status = Status::Failed(e.to_string()),
        }
        preview
    }

    /// Reads what the render has done since the last frame.
    pub fn poll(&mut self) {
        let Some(news) = self.news.clone() else { return };
        let Ok(news) = news.lock() else { return };
        loop {
            match news.try_recv() {
                Ok(News::Pages(done, total)) => {
                    if matches!(self.status, Status::Rendering(..)) {
                        self.status = Status::Rendering(done, total);
                    }
                }
                Ok(News::Done(result)) => {
                    self.status = match result {
                        Ok(rendered) => {
                            self.rendered = Some(Arc::new(rendered));
                            Status::Ready
                        }
                        Err(_) if self.cancel.load(Ordering::Acquire) => Status::Cancelled,
                        Err(why) => Status::Failed(why),
                    };
                    break;
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    if matches!(self.status, Status::Rendering(..)) {
                        self.status = Status::Failed(crate::tl_id!("ui.preview_stopped").to_string());
                    }
                    break;
                }
            }
        }
        drop(news);
        self.news = None;
    }

    /// Stops the render; what is done is dropped.
    pub fn cancel(&mut self) {
        self.cancel.store(true, Ordering::Release);
        if matches!(self.status, Status::Rendering(..)) {
            self.status = Status::Cancelled;
            self.news = None;
        }
    }

    /// The pages rendered, and how many the document has.
    pub fn pages(&self) -> (usize, usize) {
        self.rendered.as_ref().map_or((0, 0), |r| (r.pages().len(), r.total()))
    }

    /// Shows page `page` (from 0), kept within the document.
    pub fn go_to(&mut self, page: usize) {
        let (shown, _) = self.pages();
        self.page = page.min(shown.saturating_sub(1));
    }

    /// Multiplies the zoom by `by`, within [`ZOOM_RANGE`].
    pub fn zoom_by(&mut self, by: f32) {
        self.zoom = (self.zoom * by).clamp(ZOOM_RANGE.0, ZOOM_RANGE.1);
    }

    /// The picture of the page shown: its address for egui, and its bytes.
    pub fn page_picture(&mut self, ctx: &egui::Context) -> Option<(String, egui::load::Bytes)> {
        let rendered = self.rendered.clone()?;
        let path = rendered.pages().get(self.page)?;
        let uri = format!("bytes://preview/{}", path.to_string_lossy().replace('\\', "/"));
        if self.shown.as_ref().map(|page| page.index) != Some(self.page) {
            let bytes = std::fs::read(path).ok()?;
            self.shown = Some(Arc::new(ShownPage { index: self.page, uri, bytes: egui::load::Bytes::Shared(Arc::from(bytes)), ctx: ctx.clone() }));
        }
        self.shown.as_ref().map(|page| (page.uri.clone(), page.bytes.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::{Preview, Status, ZOOM_RANGE};
    use notecraft_store::testing::TempDir;

    fn settle(preview: &mut Preview) {
        let started = std::time::Instant::now();
        while matches!(preview.status, Status::Rendering(..)) && started.elapsed() < std::time::Duration::from_secs(60) {
            preview.poll();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    #[test]
    fn a_pdf_is_previewed_page_by_page_without_being_changed() {
        let t = TempDir::new("doc-preview");
        let path = t.path().join("colours.pdf");
        let pdf = crate::printout::tests::pdf_of_colours(&[(1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0)]);
        std::fs::write(&path, &pdf).expect("write");
        let mut preview = Preview::start("assets/colours.pdf", &path);
        settle(&mut preview);
        assert_eq!(preview.status, Status::Ready);
        assert_eq!(preview.pages(), (3, 3));
        let (_, bytes) = preview.page_picture(&egui::Context::default()).expect("the first page");
        assert!(bytes.starts_with(b"\x89PNG"), "a page is a picture");
        preview.go_to(9);
        assert_eq!(preview.page, 2, "the last page is as far as it goes");
        for _ in 0..20 {
            preview.zoom_by(1.25);
        }
        assert_eq!(preview.zoom, ZOOM_RANGE.1);
        for _ in 0..40 {
            preview.zoom_by(0.8);
        }
        assert_eq!(preview.zoom, ZOOM_RANGE.0);
        assert_eq!(std::fs::read(&path).expect("read"), pdf, "the attachment is only read");
    }

    #[test]
    fn missing_broken_and_cancelled_documents_say_so() {
        let t = TempDir::new("doc-preview-errors");
        let mut missing = Preview::start("assets/gone.pdf", &t.path().join("gone.pdf"));
        settle(&mut missing);
        assert!(matches!(missing.status, Status::Failed(_)), "{:?}", missing.status);
        let broken = t.path().join("broken.pdf");
        std::fs::write(&broken, b"%PDF-1.4\nnot a document").expect("write");
        let mut preview = Preview::start("assets/broken.pdf", &broken);
        settle(&mut preview);
        assert!(matches!(preview.status, Status::Failed(_)), "{:?}", preview.status);
        let big = t.path().join("big.pdf");
        std::fs::write(&big, crate::printout::tests::pdf_of_colours(&[(0.5, 0.5, 0.5); 40])).expect("write");
        let mut stopped = Preview::start("assets/big.pdf", &big);
        stopped.cancel();
        settle(&mut stopped);
        assert_eq!(stopped.status, Status::Cancelled);
        assert_eq!(stopped.pages(), (0, 0), "nothing of a stopped preview is shown");
    }
}
