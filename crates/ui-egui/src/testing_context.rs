//! Test helper: run UI code while another thread keeps asking egui to repaint.
//!
//! egui keeps its state behind one `parking_lot` read-write lock. A thread that wants to write
//! (the file watcher calling `request_repaint_of`, say) parks, and from then on new readers wait
//! behind it. So code that reads the context *inside* another read of it, such as
//! `ctx.data(|d| d.get_temp(id_from(ctx)))` where `id_from` calls `ctx.viewport_id()`, stops
//! for good when a repaint request lands between the two reads. A debug build panics after ten
//! seconds ("Failed to acquire RwLock read after 10s. Deadlock?"); a release build freezes.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// egui records a cause for every repaint request until the next pass starts, so the checks run
/// an empty pass this often to keep that record from growing for the whole run.
const CHECKS_PER_PASS: u32 = 1024;

/// Calls `check` again and again for `run_for` while a second thread asks for repaints as fast
/// as it can. Code that nests context reads hits the deadlock within a fraction of a second;
/// code that reads once and lets go finishes.
pub fn under_repaint_storm(ctx: &egui::Context, run_for: Duration, mut check: impl FnMut(&egui::Context)) {
    let storm = Storm::start(ctx);
    let started = Instant::now();
    let mut checks = 0u32;
    while started.elapsed() < run_for {
        check(ctx);
        checks += 1;
        if checks.is_multiple_of(CHECKS_PER_PASS) {
            ctx.run_ui(egui::RawInput::default(), |_| {}).drop_without_applying_deltas();
        }
    }
    storm.finish();
}

/// The thread asking for repaints. Dropped while a failed check unwinds, it still stops and is
/// joined, so it doesn't keep the context busy for the rest of the test run.
struct Storm {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Storm {
    fn start(ctx: &egui::Context) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let ctx = ctx.clone();
            let stop = Arc::clone(&stop);
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    ctx.request_repaint_of(egui::ViewportId::ROOT);
                }
            })
        };
        Self { stop, thread: Some(thread) }
    }

    /// Stops the thread and reports its panic: a deadlocked repaint request panics there.
    fn finish(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            thread.join().expect("the repaint thread finished");
        }
    }
}

impl Drop for Storm {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            // Already unwinding from a failed check: that failure is the one to report.
            let _ = thread.join();
        }
    }
}
