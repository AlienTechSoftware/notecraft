//! Document printout rendering for dropped files.
//!
//! The page editor owns insertion and persistence. This module owns the renderer boundary,
//! keeps temporary output private, and never reports a partial printout as complete.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{RenderSettings, render as render_pdf_page};

const OFFICE_EXTENSIONS: &[&str] = &["doc", "docx", "ppt", "pptx", "xls", "xlsx", "odt", "odp", "ods", "rtf"];

pub(crate) struct Rendered {
    workspace: PathBuf,
    pages: Vec<PathBuf>,
    /// How many pages the document has: more than `pages` when only the first were rendered.
    total: usize,
}

impl Rendered {
    pub(crate) fn pages(&self) -> &[PathBuf] {
        &self.pages
    }

    pub(crate) fn total(&self) -> usize {
        self.total
    }
}

const DEFAULT_SCALE: f32 = 2.0;
// Automatic previews should not allocate an unbounded pixmap or start eight renderers at once.
const PREVIEW_MAX_SIDE: f32 = 4096.0;
const PREVIEW_MAX_PIXELS: f32 = 4_000_000.0;
// An explicit printout renders large pages smaller instead of refusing them: no page is rendered
// past this many pixels, and the pages being rendered at once stay within the second budget, so
// an A0 plan or a page at the PDF size limit cannot exhaust memory however many workers run.
const PAGE_MAX_PIXELS: f32 = 16_000_000.0;
const IN_FLIGHT_MAX_PIXELS: f32 = 64_000_000.0;

/// The scale an explicit printout renders a page of `width` by `height` points at: the usual
/// scale, lowered so the pixmap fits the pixel budget. `None` for a page with no real size.
fn page_scale(width: f32, height: f32) -> Option<f32> {
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return None;
    }
    Some(DEFAULT_SCALE.min((PAGE_MAX_PIXELS / (width * height)).sqrt()))
}

fn preview_dimensions_fit(width: f32, height: f32) -> bool {
    let width = (width * DEFAULT_SCALE).floor();
    let height = (height * DEFAULT_SCALE).floor();
    (1.0..=PREVIEW_MAX_SIDE).contains(&width) && (1.0..=PREVIEW_MAX_SIDE).contains(&height) && width * height <= PREVIEW_MAX_PIXELS
}

/// How long LibreOffice may take to turn an Office document into a PDF.
const OFFICE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);

impl Drop for Rendered {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.workspace);
    }
}

pub(crate) fn supports(source: &Path) -> bool {
    let Some(extension) = source.extension().and_then(OsStr::to_str) else { return false };
    let extension = extension.to_ascii_lowercase();
    extension == "pdf" || OFFICE_EXTENSIONS.contains(&extension.as_str())
}

/// Renders `source` (a PDF, or an Office document by way of a PDF) to one picture a page, in a
/// workspace of its own that goes with the result, telling `progress` how many pages of how many
/// are done as they finish.
pub(crate) fn render_with(source: &Path, progress: &(dyn Fn(usize, usize) + Sync)) -> Result<Rendered, String> {
    render_bounded(source, progress, &std::sync::atomic::AtomicBool::new(false), None)
}

/// As [`render_with`], stopping as soon as `cancel` is set and rendering at most `most` pages.
/// The source document is only read: an Office document is turned into a PDF in the workspace.
pub(crate) fn render_bounded(
    source: &Path,
    progress: &(dyn Fn(usize, usize) + Sync),
    cancel: &std::sync::atomic::AtomicBool,
    most: Option<usize>,
) -> Result<Rendered, String> {
    if !supports(source) {
        return Err(crate::tl_id!("ui.printout_unsupported").to_string());
    }
    let workspace = temporary_workspace()?;
    fs::create_dir_all(&workspace).map_err(|e| crate::i18n::format_message_id("ui.printout_workspace_failed", &[("error", &e.to_string())]))?;
    let result = render_in_workspace(source, &workspace, progress, cancel, most);
    match result {
        Ok((pages, total)) => Ok(Rendered { workspace, pages, total }),
        Err(error) => {
            let _ = fs::remove_dir_all(&workspace);
            Err(error)
        }
    }
}

fn render_in_workspace(
    source: &Path,
    workspace: &Path,
    progress: &(dyn Fn(usize, usize) + Sync),
    cancel: &std::sync::atomic::AtomicBool,
    most: Option<usize>,
) -> Result<(Vec<PathBuf>, usize), String> {
    let pdf = if source.extension().and_then(OsStr::to_str).is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
        source.to_path_buf()
    } else {
        office_to_pdf(source, workspace, cancel)?
    };
    let (pages, total) = render_pdf_with(&pdf, workspace, progress, cancel, most)?;
    if pages.is_empty() {
        return Err(crate::tl_id!("ui.printout_no_pages").to_string());
    }
    Ok((pages, total))
}

#[cfg(test)]
fn render_pdf(pdf_path: &Path, workspace: &Path) -> Result<Vec<PathBuf>, String> {
    render_pdf_with(pdf_path, workspace, &|_, _| {}, &std::sync::atomic::AtomicBool::new(false), None).map(|(pages, _)| pages)
}

/// What a stopped render says.
pub(crate) const CANCELLED: &str = "cancelled";

/// Renders every page of a PDF to a PNG in `workspace`, in the document's order. The pages are
/// rendered side by side, one thread to a core, each with its own reading of the document: one
/// after another, a fifteen-page printout took about two seconds.
fn render_pdf_with(
    pdf_path: &Path,
    workspace: &Path,
    progress: &(dyn Fn(usize, usize) + Sync),
    cancel: &std::sync::atomic::AtomicBool,
    most: Option<usize>,
) -> Result<(Vec<PathBuf>, usize), String> {
    let data = Arc::new(fs::read(pdf_path).map_err(|e| crate::i18n::format_message_id("ui.printout_read_pdf_failed", &[("error", &e.to_string())]))?);
    let (total, count, scales, largest) = {
        let pdf =
            Pdf::new(data.clone()).map_err(|e| crate::i18n::format_message_id("ui.printout_parse_pdf_failed", &[("error", &format!("{e:?}"))]))?;
        let total = pdf.pages().len();
        let count = most.map_or(total, |most| total.min(most));
        // Every page is measured before any is rendered. A preview refuses a page past its
        // limits; an explicit printout renders it smaller, within the pixel budget.
        let mut scales = Vec::with_capacity(count);
        let mut largest = 1.0f32;
        for (index, page) in pdf.pages().iter().take(count).enumerate() {
            if cancel.load(std::sync::atomic::Ordering::Acquire) {
                return Err(CANCELLED.into());
            }
            let (width, height) = page.render_dimensions();
            let scale = if most.is_some() {
                if !preview_dimensions_fit(width, height) {
                    return Err(crate::i18n::format_message_id("ui.printout_page_too_large_preview", &[("page", &(index + 1).to_string())]));
                }
                DEFAULT_SCALE
            } else {
                page_scale(width, height)
                    .ok_or_else(|| crate::i18n::format_message_id("ui.printout_page_invalid_dimensions", &[("page", &(index + 1).to_string())]))?
            };
            largest = largest.max(width * scale * height * scale);
            scales.push(scale);
        }
        (total, count, scales, largest)
    };
    let pages_dir = workspace.join("pages");
    fs::create_dir_all(&pages_dir).map_err(|e| crate::i18n::format_message_id("ui.printout_pages_folder_failed", &[("error", &e.to_string())]))?;
    let thread_cap = if most.is_some() { 2 } else { 8 };
    // Workers are also sized to the pixel budget, so several large pages at once stay bounded.
    let by_budget = ((IN_FLIGHT_MAX_PIXELS / largest).floor() as usize).clamp(1, thread_cap);
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get).clamp(1, thread_cap).min(by_budget).min(count.max(1));
    let done = std::sync::atomic::AtomicUsize::new(0);
    let results: Vec<Result<Vec<(usize, PathBuf)>, String>> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|worker| {
                let (data, pages_dir, done) = (data.clone(), &pages_dir, &done);
                let scales = &scales;
                scope.spawn(move || -> Result<Vec<(usize, PathBuf)>, String> {
                    let pdf = Pdf::new(data)
                        .map_err(|e| crate::i18n::format_message_id("ui.printout_parse_pdf_failed", &[("error", &format!("{e:?}"))]))?;
                    let interpreter = InterpreterSettings::default();
                    let mut mine = Vec::new();
                    for (index, page) in pdf.pages().iter().enumerate().take(count).skip(worker).step_by(threads) {
                        if cancel.load(std::sync::atomic::Ordering::Acquire) {
                            return Err(CANCELLED.into());
                        }
                        let scale = scales.get(index).copied().unwrap_or(DEFAULT_SCALE);
                        let settings = RenderSettings { x_scale: scale, y_scale: scale, bg_color: WHITE, ..Default::default() };
                        let pixmap = render_pdf_page(page, &interpreter, &settings);
                        let path = pages_dir.join(format!("page-{:03}.png", index + 1));
                        let png = pixmap.into_png().map_err(|e| {
                            crate::i18n::format_message_id(
                                "ui.printout_encode_failed",
                                &[("page", &(index + 1).to_string()), ("error", &e.to_string())],
                            )
                        })?;
                        fs::write(&path, png).map_err(|e| {
                            crate::i18n::format_message_id(
                                "ui.printout_write_failed",
                                &[("page", &(index + 1).to_string()), ("error", &e.to_string())],
                            )
                        })?;
                        mine.push((index, path));
                        progress(done.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1, count);
                    }
                    Ok(mine)
                })
            })
            .collect();
        workers.into_iter().map(|w| w.join().unwrap_or_else(|_| Err(crate::tl_id!("ui.printout_page_render_failed").to_string()))).collect()
    });
    let mut pages: Vec<(usize, PathBuf)> = Vec::with_capacity(count);
    for result in results {
        pages.extend(result?);
    }
    pages.sort_by_key(|(index, _)| *index);
    Ok((pages.into_iter().map(|(_, path)| path).collect(), total))
}

/// Runs LibreOffice to make a PDF, stopping it when `cancel` is set or it takes too long.
fn run_office(
    executable: &OsStr,
    source: &Path,
    workspace: &Path,
    cancel: &std::sync::atomic::AtomicBool,
    deadline: std::time::Instant,
) -> std::io::Result<std::process::Output> {
    let child = Command::new(executable)
        .args(["--headless", "--convert-to", "pdf", "--outdir"])
        .arg(workspace)
        .arg(source)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()?;
    wait_draining(child, cancel, deadline)
}

/// Waits for `child`, draining its stderr on a thread of its own and keeping the first 4 KiB for
/// the error text. A child that writes more than a pipe holds would otherwise block on the full
/// pipe and be killed at the deadline for a conversion that would have finished.
fn wait_draining(
    mut child: std::process::Child,
    cancel: &std::sync::atomic::AtomicBool,
    deadline: std::time::Instant,
) -> std::io::Result<std::process::Output> {
    let mut stderr = child.stderr.take();
    let drain = std::thread::spawn(move || {
        use std::io::Read as _;
        let mut kept = Vec::new();
        if let Some(pipe) = stderr.as_mut() {
            let mut buffer = [0u8; 8192];
            loop {
                match pipe.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(read) => {
                        if kept.len() < 4096 {
                            kept.extend_from_slice(&buffer[..read.min(4096 - kept.len())]);
                        }
                    }
                }
            }
        }
        kept
    });
    loop {
        if let Some(status) = child.try_wait()? {
            let stderr = drain.join().unwrap_or_default();
            return Ok(std::process::Output { status, stdout: Vec::new(), stderr });
        }
        if cancel.load(std::sync::atomic::Ordering::Acquire) || std::time::Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            let _ = drain.join();
            let why = if cancel.load(std::sync::atomic::Ordering::Acquire) {
                CANCELLED.to_string()
            } else {
                crate::tl_id!("ui.printout_office_too_long").to_string()
            };
            return Err(std::io::Error::other(why));
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// Where LibreOffice puts the PDF of `source` in `workspace`: the file name with its last
/// extension replaced by `.pdf`, dots in the name kept. `Budget 2.0.xlsx` becomes
/// `Budget 2.0.pdf`, not `Budget 2.pdf`.
fn converted_pdf_path(workspace: &Path, source: &Path) -> PathBuf {
    let mut name: OsString = source.file_stem().map(OsStr::to_os_string).unwrap_or_else(|| OsString::from("printout"));
    name.push(".pdf");
    workspace.join(name)
}

fn office_to_pdf(source: &Path, workspace: &Path, cancel: &std::sync::atomic::AtomicBool) -> Result<PathBuf, String> {
    let mut last_error = String::new();
    let deadline = std::time::Instant::now() + OFFICE_TIMEOUT;
    for executable in office_renderers() {
        if cancel.load(std::sync::atomic::Ordering::Acquire) {
            return Err(CANCELLED.into());
        }
        if std::time::Instant::now() >= deadline {
            return Err(crate::tl_id!("ui.printout_office_too_long").to_string());
        }
        match run_office(&executable, source, workspace, cancel, deadline) {
            Err(error) if error.to_string() == CANCELLED => return Err(CANCELLED.into()),
            Ok(output) if output.status.success() => {
                let pdf = converted_pdf_path(workspace, source);
                if pdf.is_file() {
                    return Ok(pdf);
                }
                last_error = crate::i18n::format_message_id("ui.printout_office_no_pdf", &[("program", &executable.to_string_lossy().into_owned())]);
            }
            Ok(output) => last_error = format!("{}: {}", executable.to_string_lossy(), String::from_utf8_lossy(&output.stderr).trim()),
            Err(error) => last_error = format!("{}: {error}", executable.to_string_lossy()),
        }
    }
    Err(crate::i18n::format_message_id("ui.printout_office_failed", &[("error", &last_error)]))
}

fn office_renderers() -> Vec<OsString> {
    #[cfg(windows)]
    {
        let mut renderers = vec![OsString::from("soffice"), OsString::from("libreoffice")];
        if let Some(program_files) = std::env::var_os("ProgramFiles") {
            renderers.push(Path::new(&program_files).join("LibreOffice/program/soffice.exe").into_os_string());
        }
        if let Some(program_files_x86) = std::env::var_os("ProgramFiles(x86)") {
            renderers.push(Path::new(&program_files_x86).join("LibreOffice/program/soffice.exe").into_os_string());
        }
        if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
            renderers.push(Path::new(&local_app_data).join("Programs/LibreOffice/program/soffice.exe").into_os_string());
        }
        renderers
    }
    #[cfg(not(windows))]
    {
        vec![OsString::from("soffice"), OsString::from("libreoffice")]
    }
}

/// A printout being made off the window's thread: rendered, its document attached to the page,
/// and its pages copied into the page's folder. On a synced folder the copying alone took over a
/// second for fifteen pages, and the whole of it froze the page until it was done.
pub(crate) struct Job {
    /// The page it is for, and the name of the document.
    pub dir: PathBuf,
    pub name: String,
    /// How many pages are rendered, of how many, as last heard.
    pub pages: (usize, usize),
    news: std::sync::mpsc::Receiver<News>,
}

/// What a printout job is done with: the document's link in the page's folder and the links of
/// its pages, in order.
pub(crate) struct Made {
    pub link: String,
    pub images: Vec<String>,
}

enum News {
    Pages(usize, usize),
    Done(Result<Made, String>),
}

impl Job {
    /// Starts making a printout of `file` for the page in `dir`.
    pub(crate) fn start(dir: &Path, file: &Path) -> Job {
        let (tell, news) = std::sync::mpsc::channel();
        let (page, source) = (dir.to_path_buf(), file.to_path_buf());
        let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let job_name = name.clone();
        let spawned = std::thread::Builder::new().name("notecraft-printout".into()).spawn({
            let tell = tell.clone();
            move || {
                let progress = std::sync::Mutex::new(tell.clone());
                let made = make(&page, &source, &job_name, &|done, total| {
                    if let Ok(tell) = progress.lock() {
                        let _ = tell.send(News::Pages(done, total));
                    }
                });
                let _ = tell.send(News::Done(made));
            }
        });
        if let Err(e) = spawned {
            let _ = tell.send(News::Done(Err(crate::i18n::format_message_id("ui.printout_start_failed", &[("error", &e.to_string())]))));
        }
        Job { dir: dir.to_path_buf(), name, pages: (0, 0), news }
    }

    /// What has happened since this was last asked: `Some` once the job is done.
    pub(crate) fn poll(&mut self) -> Option<Result<Made, String>> {
        loop {
            match self.news.try_recv() {
                Ok(News::Pages(done, total)) => self.pages = (done, total),
                Ok(News::Done(made)) => return Some(made),
                Err(std::sync::mpsc::TryRecvError::Empty) => return None,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => return Some(Err(crate::tl_id!("ui.printout_stopped").to_string())),
            }
        }
    }
}

/// Renders `source`, attaches it to the page in `dir`, and copies its pages into the page's
/// folder, taking them back out again if any could not be stored.
fn make(dir: &Path, source: &Path, name: &str, progress: &(dyn Fn(usize, usize) + Sync)) -> Result<Made, String> {
    let rendered = render_with(source, progress)?;
    let link = notecraft_store::assets::attach_file(dir, source)
        .map_err(|_| crate::i18n::format_message_id("ui.could_not_attach_name_before_rendering_its_pages", &[("name", name)]))?;
    let base = link
        .strip_prefix("assets/")
        .and_then(|link| Path::new(link).file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .ok_or_else(|| crate::tl_id!("ui.the_attachment_returned_an_invalid_page_link").to_string())?;
    let images = store_printout_pages(&dir.join("assets"), &base, rendered.pages()).map_err(|(page, error)| {
        crate::i18n::format_message_id("ui.could_not_store_printout_page_page_error", &[("page", &page.to_string()), ("error", &error.to_string())])
    })?;
    Ok(Made { link, images })
}

/// Claims each image name without replacing an existing asset, even if another print is being
/// stored at the same time. Rollback removes only the files this render created.
fn store_printout_pages(assets: &Path, base: &str, pages: &[PathBuf]) -> Result<Vec<String>, (usize, std::io::Error)> {
    let mut names = Vec::with_capacity(pages.len());
    for (index, source) in pages.iter().enumerate() {
        let page = index + 1;
        match store_printout_page(assets, base, page, source) {
            Ok(name) => names.push(name),
            Err(error) => {
                for name in &names {
                    let _ = fs::remove_file(assets.join(name));
                }
                return Err((page, error));
            }
        }
    }
    Ok(names.into_iter().map(|name| format!("assets/{name}")).collect())
}

fn store_printout_page(assets: &Path, base: &str, page: usize, source: &Path) -> std::io::Result<String> {
    let mut source = fs::File::open(source)?;
    for variant in 1..=10_000 {
        let name = if variant == 1 { format!("{base}.printout-{page:03}.png") } else { format!("{base} ({variant}).printout-{page:03}.png") };
        let target = assets.join(&name);
        let mut output = match fs::File::create_new(&target) {
            Ok(output) => output,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        };
        if let Err(error) = std::io::copy(&mut source, &mut output) {
            drop(output);
            let _ = fs::remove_file(target);
            return Err(error);
        }
        return Ok(name);
    }
    Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, crate::tl_id!("ui.printout_no_free_name").to_string()))
}

fn temporary_workspace() -> Result<PathBuf, String> {
    // A counter makes the name unique within the process: the clock can give two calls the same
    // stamp (macOS keeps microseconds), and then one printout would delete the other's pages (#616).
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| crate::i18n::format_message_id("ui.printout_clock_failed", &[("error", &e.to_string())]))?
        .as_nanos();
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    Ok(std::env::temp_dir().join(format!("notecraft-printout-{}-{stamp}-{n}", std::process::id())))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{render_pdf, supports, temporary_workspace};
    use std::fs;
    use std::io::Write as IoWrite;
    use std::path::Path;

    #[test]
    fn preview_bounds_keep_normal_pages_and_reject_oversize_or_invalid_dimensions() {
        let fits = super::preview_dimensions_fit;
        assert!(fits(595.0, 842.0));
        assert!(!fits(1500.0, 1500.0));
        assert!(!fits(2500.0, 100.0));
        assert!(!fits(f32::NAN, 100.0));
        assert!(!fits(0.0, 100.0));
        assert!(!fits(0.1, 100.0));
    }

    #[test]
    fn a_large_page_is_rendered_smaller_within_the_pixel_budget_not_refused() {
        let scale = super::page_scale;
        assert_eq!(scale(595.0, 842.0), Some(2.0), "an A4 page keeps the usual scale");
        // A0 plan drawings and a page at the PDF size limit both fit the budget.
        for (width, height) in [(2384.0, 3370.0), (14400.0, 14400.0)] {
            let scale = scale(width, height).expect("a real size");
            assert!(scale < 2.0, "{width}x{height} at {scale}");
            assert!(width * scale * height * scale <= super::PAGE_MAX_PIXELS * 1.001, "{width}x{height} at {scale} fits the budget");
        }
        assert_eq!(scale(0.0, 100.0), None);
        assert_eq!(scale(f32::NAN, 100.0), None);
        assert_eq!(scale(100.0, f32::INFINITY), None);
    }

    /// The whole path: a one-page PDF at the largest size the format allows renders, bounded,
    /// instead of allocating gigabytes.
    #[test]
    fn a_page_at_the_pdf_size_limit_renders_bounded() {
        let workspace = temporary_workspace().expect("temporary workspace");
        fs::create_dir_all(&workspace).expect("create temporary workspace");
        let pdf_path = workspace.join("huge.pdf");
        fs::write(&pdf_path, pdf_with_mediabox(14400, 14400)).expect("write sample PDF");
        let pages = render_pdf(&pdf_path, &workspace).expect("render huge page");
        assert_eq!(pages.len(), 1);
        use image::GenericImageView as _;
        let image = image::open(&pages[0]).expect("a PNG");
        assert!(image.width() <= 4001 && image.height() <= 4001, "bounded: {}x{}", image.width(), image.height());
        fs::remove_dir_all(workspace).expect("remove temporary workspace");
    }

    #[test]
    fn the_converted_pdf_keeps_dots_in_the_file_name() {
        let workspace = Path::new("workspace");
        assert_eq!(super::converted_pdf_path(workspace, Path::new("Budget 2.0.xlsx")), workspace.join("Budget 2.0.pdf"));
        assert_eq!(super::converted_pdf_path(workspace, Path::new("Q1.2027 plan.docx")), workspace.join("Q1.2027 plan.pdf"));
        assert_eq!(super::converted_pdf_path(workspace, Path::new("brief.docx")), workspace.join("brief.pdf"));
    }

    /// A converter that writes far more than a pipe holds to stderr still finishes, and the
    /// first part of what it said is kept.
    #[cfg(unix)]
    #[test]
    fn a_chatty_converter_is_drained_and_finishes() {
        let child = std::process::Command::new("sh")
            .args(["-c", "head -c 262144 /dev/zero >&2"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("spawn sh");
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        let output = super::wait_draining(child, &cancel, deadline).expect("the child finishes");
        assert!(output.status.success());
        assert_eq!(output.stderr.len(), 4096, "the first 4 KiB are kept");
    }

    /// A one-page PDF of the given size in points, filled red.
    fn pdf_with_mediabox(width: u32, height: u32) -> Vec<u8> {
        let content = format!("1 0 0 rg 0 0 {width} {height} re f");
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] /Contents 4 0 R >>"),
            format!("<< /Length {} >>\nstream\n{}\nendstream", content.len(), content),
        ];
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = vec![0usize];
        for (index, object) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            write!(pdf, "{} 0 obj\n{}\nendobj\n", index + 1, object).expect("write PDF object");
        }
        let xref_offset = pdf.len();
        write!(pdf, "xref\n0 {}\n0000000000 65535 f \n", offsets.len()).expect("write PDF xref");
        for offset in offsets.iter().skip(1) {
            writeln!(pdf, "{offset:010} 00000 n ").expect("write PDF xref entry");
        }
        write!(pdf, "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n", offsets.len()).expect("write PDF trailer");
        pdf
    }

    #[test]
    fn two_printout_workspaces_in_a_row_never_share_a_name() {
        let names: Vec<_> = (0..50).map(|_| temporary_workspace().expect("a workspace name")).collect();
        let unique: std::collections::HashSet<_> = names.iter().collect();
        assert_eq!(unique.len(), names.len(), "every workspace has its own folder (#616)");
    }

    #[test]
    fn same_name_printouts_do_not_overwrite_or_rollback_existing_images() {
        let workspace = tempfile::tempdir().expect("temporary folder");
        let dir = workspace.path();
        let old = dir.join("Report.pdf.printout-001.png");
        fs::write(&old, b"first print").expect("old image");
        let source = dir.join("rendered.png");
        fs::write(&source, b"second print").expect("rendered page");
        let images = super::store_printout_pages(dir, "Report.pdf", std::slice::from_ref(&source)).expect("store second print");
        assert_eq!(images, ["assets/Report.pdf (2).printout-001.png"]);
        let second = dir.join("Report.pdf (2).printout-001.png");
        assert_eq!(fs::read(&old).expect("older image"), b"first print");
        assert_eq!(fs::read(&second).expect("renamed image"), b"second print");

        let (failed, _) = super::store_printout_pages(dir, "Report.pdf", &[source, dir.join("missing.png")]).expect_err("second page fails");
        assert_eq!(failed, 2);
        assert_eq!(fs::read(old).expect("older image remains"), b"first print");
        assert_eq!(fs::read(second).expect("second image remains"), b"second print");
        assert!(!dir.join("Report.pdf (3).printout-001.png").exists(), "only this render's partial output is removed");
    }

    #[test]
    fn supports_pdf_and_office_documents() {
        for path in ["brief.pdf", "brief.docx", "slides.pptx", "sheet.xlsx", "text.rtf"] {
            assert!(supports(Path::new(path)), "{path}");
        }
        assert!(!supports(Path::new("picture.png")));
        assert!(!supports(Path::new("notes.txt")));
    }

    #[test]
    fn renders_pdf_pages_to_png() {
        let workspace = temporary_workspace().expect("temporary workspace");
        fs::create_dir_all(&workspace).expect("create temporary workspace");
        let pdf_path = workspace.join("sample.pdf");
        fs::write(&pdf_path, minimal_pdf()).expect("write sample PDF");

        let pages = render_pdf(&pdf_path, &workspace).expect("render sample PDF");

        assert_eq!(pages.len(), 1);
        assert!(fs::read(&pages[0]).expect("read PNG").starts_with(b"\x89PNG\r\n\x1a\n"));
        fs::remove_dir_all(workspace).expect("remove temporary workspace");
    }

    /// The pages of a printout are rendered side by side, one thread to a core, and still come
    /// out in the document's order.
    #[test]
    fn many_pages_render_side_by_side_in_order() {
        let workspace = temporary_workspace().expect("temporary workspace");
        fs::create_dir_all(&workspace).expect("create temporary workspace");
        let pdf_path = workspace.join("colours.pdf");
        let colours = [(1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0), (1.0, 1.0, 0.0), (0.0, 1.0, 1.0), (1.0, 0.0, 1.0), (0.0, 0.0, 0.0)];
        fs::write(&pdf_path, pdf_of_colours(&colours)).expect("write sample PDF");
        let seen = std::sync::atomic::AtomicUsize::new(0);
        let pages = super::render_pdf_with(
            &pdf_path,
            &workspace,
            &|done, total| {
                assert_eq!(total, colours.len());
                seen.fetch_max(done, std::sync::atomic::Ordering::SeqCst);
            },
            &std::sync::atomic::AtomicBool::new(false),
            None,
        )
        .expect("render")
        .0;
        assert_eq!(pages.len(), colours.len());
        assert_eq!(seen.load(std::sync::atomic::Ordering::SeqCst), colours.len(), "progress reached the last page");
        for (page, (r, g, b)) in pages.iter().zip(colours) {
            let img = image::open(page).expect("a PNG").to_rgb8();
            let px = img.get_pixel(img.width() / 2, img.height() / 2).0;
            let want = [(r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8];
            assert_eq!(px, want, "{page:?} is the page of that colour");
        }
        fs::remove_dir_all(workspace).expect("remove temporary workspace");
    }

    /// Issue #305: a preview renders at most so many pages, says how many the document has,
    /// and stops when it is cancelled; a document that is not a PDF says so.
    #[test]
    fn a_bounded_render_stops_at_its_limit_and_when_cancelled() {
        let workspace = temporary_workspace().expect("temporary workspace");
        fs::create_dir_all(&workspace).expect("create temporary workspace");
        let pdf_path = workspace.join("three.pdf");
        fs::write(&pdf_path, pdf_of_colours(&[(1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0)])).expect("write sample PDF");
        let before = fs::read(&pdf_path).expect("read");
        let off = std::sync::atomic::AtomicBool::new(false);
        let rendered = super::render_bounded(&pdf_path, &|_, _| {}, &off, Some(2)).expect("render");
        assert_eq!((rendered.pages().len(), rendered.total()), (2, 3), "two pages rendered of three");
        assert_eq!(fs::read(&pdf_path).expect("read"), before, "the document is only read");
        let on = std::sync::atomic::AtomicBool::new(true);
        assert_eq!(super::render_bounded(&pdf_path, &|_, _| {}, &on, None).err().as_deref(), Some(super::CANCELLED));
        let broken = workspace.join("broken.pdf");
        fs::write(&broken, b"%PDF-1.4\nthis is not a document").expect("write");
        assert!(super::render_bounded(&broken, &|_, _| {}, &off, None).is_err(), "a broken PDF is an error, not a blank page");
        drop(rendered);
        fs::remove_dir_all(workspace).expect("remove temporary workspace");
    }

    /// A PDF of one page per colour, each filled with it.
    pub(crate) fn pdf_of_colours(colours: &[(f32, f32, f32)]) -> Vec<u8> {
        let n = colours.len();
        let mut objects = vec!["<< /Type /Catalog /Pages 2 0 R >>".to_owned()];
        let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 3 + 2 * i)).collect();
        objects.push(format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")));
        for (i, (r, g, b)) in colours.iter().enumerate() {
            let content = format!("{r} {g} {b} rg 0 0 200 200 re f");
            objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents {} 0 R >>", 4 + 2 * i));
            objects.push(format!("<< /Length {} >>\nstream\n{}\nendstream", content.len(), content));
        }
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = vec![0usize];
        for (index, object) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            write!(pdf, "{} 0 obj\n{}\nendobj\n", index + 1, object).expect("write PDF object");
        }
        let xref_offset = pdf.len();
        write!(pdf, "xref\n0 {}\n0000000000 65535 f \n", offsets.len()).expect("write PDF xref");
        for offset in offsets.iter().skip(1) {
            writeln!(pdf, "{offset:010} 00000 n ").expect("write PDF xref entry");
        }
        write!(pdf, "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n", offsets.len()).expect("write PDF trailer");
        pdf
    }

    fn minimal_pdf() -> Vec<u8> {
        let content = "BT /F1 12 Tf 72 720 Td (Hello) Tj ET";
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_owned(),
            format!("<< /Length {} >>\nstream\n{}\nendstream", content.len(), content),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        ];
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = vec![0usize];
        for (index, object) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            write!(pdf, "{} 0 obj\n{}\nendobj\n", index + 1, object).expect("write PDF object");
        }
        let xref_offset = pdf.len();
        write!(pdf, "xref\n0 {}\n0000000000 65535 f \n", offsets.len()).expect("write PDF xref");
        for offset in offsets.iter().skip(1) {
            writeln!(pdf, "{offset:010} 00000 n ").expect("write PDF xref entry");
        }
        write!(pdf, "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n", offsets.len()).expect("write PDF trailer");
        pdf
    }
}
