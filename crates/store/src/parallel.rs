//! Work on many files at once, or one after another where threads cannot be started.

use rayon::prelude::*;

/// Whether there are threads to share work with. A system that is out of them refuses new ones,
/// and rayon would then stop the program the first time it is asked for anything.
fn threads() -> bool {
    use std::error::Error as _;
    static THREADS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    // The browser has none. Nothing is started there, so that others find rayon as they expect it.
    if cfg!(target_arch = "wasm32") {
        return false;
    }
    // Refused because somebody else started them already is as good.
    *THREADS.get_or_init(|| rayon::ThreadPoolBuilder::new().build_global().map_or_else(|e| e.source().is_none(), |()| true))
}

/// What `f` makes of each of `items`, in their order. At least `together` are done by one thread.
pub(crate) fn map<T: Send, R: Send>(items: Vec<T>, together: usize, f: impl Fn(T) -> R + Sync + Send) -> Vec<R> {
    if threads() { items.into_par_iter().with_min_len(together).map(f).collect() } else { items.into_iter().map(f).collect() }
}
