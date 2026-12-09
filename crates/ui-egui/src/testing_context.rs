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
use std::time::{Duration, Instant};

/// Calls `check` again and again for `run_for` while a second thread asks for repaints as fast
/// as it can. Code that nests context reads hits the deadlock within a fraction of a second;
/// code that reads once and lets go finishes.
pub fn under_repaint_storm(ctx: &egui::Context, run_for: Duration, mut check: impl FnMut(&egui::Context)) {
    let stop = Arc::new(AtomicBool::new(false));
    let storm = {
        let ctx = ctx.clone();
        let stop = Arc::clone(&stop);
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                ctx.request_repaint_of(egui::ViewportId::ROOT);
            }
        })
    };
    let started = Instant::now();
    while started.elapsed() < run_for {
        check(ctx);
    }
    stop.store(true, Ordering::Relaxed);
    storm.join().expect("the repaint thread finished");
}
