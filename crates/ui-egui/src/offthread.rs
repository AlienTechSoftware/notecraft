//! Work done away from the window's thread, so that a click or a letter is not held up by it.
//!
//! In a small notebook the answer comes at once, and is waited for a moment so that nothing
//! flickers. In a large one the window carries on and takes the answer in a later frame.

use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How long the window waits for an answer before it carries on without: less than a frame.
pub const MOMENT: Duration = Duration::from_millis(12);

/// An answer that is here, or on its way.
pub enum Answer<T> {
    Here(T),
    Coming(Receiver<T>),
}

/// Does `job` on a thread of its own and waits `wait` for it. Where no thread can be had, as in
/// the browser, it is done here.
pub fn ask<T: Send + 'static>(name: &str, wait: Duration, job: impl FnOnce() -> T + Send + 'static) -> Answer<T> {
    if cfg!(target_arch = "wasm32") {
        return Answer::Here(job());
    }
    // Kept where it can be taken back from, should the thread not start.
    let job = Arc::new(Mutex::new(Some(job)));
    let theirs = job.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let started = std::thread::Builder::new().name(name.into()).spawn(move || {
        let job = theirs.lock().ok().and_then(|mut job| job.take());
        if let Some(job) = job {
            let _ = tx.send(job());
        }
    });
    if started.is_err()
        && let Some(job) = job.lock().ok().and_then(|mut job| job.take())
    {
        return Answer::Here(job());
    }
    match rx.recv_timeout(wait) {
        Ok(answer) => Answer::Here(answer),
        // Gone without an answer: whoever asks next finds that out too.
        Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => Answer::Coming(rx),
    }
}

/// The answer on its way in `coming`, if it is in; `coming` is then empty. While it is not, the
/// next frame is asked for soon. An answer that will never come is dropped.
pub fn take<T>(ctx: &egui::Context, coming: &mut Option<Receiver<T>>) -> Option<T> {
    match coming.as_ref()?.try_recv() {
        Ok(answer) => {
            *coming = None;
            // What it is for may have been drawn already in this frame.
            ctx.request_repaint();
            Some(answer)
        }
        Err(TryRecvError::Empty) => {
            ctx.request_repaint_after(Duration::from_millis(16));
            None
        }
        Err(TryRecvError::Disconnected) => {
            *coming = None;
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quick_answer_is_here_and_a_slow_one_comes_later() {
        assert!(matches!(ask("quick", Duration::from_secs(10), || 7), Answer::Here(7)));
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let Answer::Coming(rx) = ask("slow", Duration::ZERO, move || wait.recv().map(|()| 8)) else { panic!("it cannot be here yet") };
        let ctx = egui::Context::default();
        let mut coming = Some(rx);
        assert!(take(&ctx, &mut coming).is_none() && coming.is_some(), "still on its way");
        go.send(()).expect("go");
        let mut answer = None;
        while coming.is_some() {
            answer = take(&ctx, &mut coming);
        }
        assert_eq!(answer, Some(Ok(8)));
    }
}
