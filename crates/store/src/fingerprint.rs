//! The SHA-256 of a file, which ties the text read from a picture or a drawing to the very bytes
//! it was read from: an OCR file (`<picture>.ocr.json`) carries the one it was made from, and its
//! text counts only while the two are the same.

use crate::search::SETTLE;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::SystemTime;

/// How many files' hashes are kept. Past this all are dropped and taken again as they are needed.
const KEPT: usize = 10_000;

/// A file's size and modification time when it was hashed, and the hash.
type Kept = (u64, SystemTime, String);

/// The SHA-256 of the file at `path`, in hex, kept while the file's size and time are unchanged:
/// search and the window ask for it far more often than a picture changes. A file changed so
/// recently that a second change could keep the same time is read every time.
pub fn of_file(path: &Path) -> std::io::Result<String> {
    let metadata = std::fs::metadata(path)?;
    let size = metadata.len();
    let settled = modified(&metadata).filter(|modified| SystemTime::now().duration_since(*modified).is_ok_and(|age| age >= SETTLE));
    let Some(modified) = settled else { return of_file_now(path) };
    if let Some((kept_size, kept_modified, kept)) = cache().get(path)
        && (*kept_size, *kept_modified) == (size, modified)
    {
        return Ok(kept.clone());
    }
    let hash = of_file_now(path)?;
    let mut cache = cache();
    if cache.len() >= KEPT {
        cache.clear();
    }
    cache.insert(path.to_path_buf(), (size, modified, hash.clone()));
    Ok(hash)
}

/// A file's last change, where the platform reports one. The browser build's file shim has no
/// modification time, so there a file is hashed every time, from memory.
#[cfg(not(target_arch = "wasm32"))]
fn modified(metadata: &std::fs::Metadata) -> Option<SystemTime> {
    metadata.modified().ok()
}

#[cfg(target_arch = "wasm32")]
fn modified(_: &std::fs::Metadata) -> Option<SystemTime> {
    None
}

/// Forgets the hashes of every file under `dir`, with the rest of what a locked section held.
pub(crate) fn forget_under(dir: &Path) {
    cache().retain(|file, _| !file.starts_with(dir));
}

/// The SHA-256 of the file at `path`, in hex, read from the file every time: for a step that cannot
/// be taken back.
pub fn of_file_now(path: &Path) -> std::io::Result<String> {
    use sha2::{Digest, Sha256};
    let mut file = std::fs::File::open(path)?;
    let mut hash = Sha256::new();
    std::io::copy(&mut file, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()))
}

fn cache() -> MutexGuard<'static, HashMap<PathBuf, Kept>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Kept>>> = OnceLock::new();
    // Each entry is whole before it is put in, so a panic elsewhere leaves nothing half-written.
    CACHE.get_or_init(Mutex::default).lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    fn set_age(path: &Path, seconds: u64) {
        let when = SystemTime::now() - std::time::Duration::from_secs(seconds);
        std::fs::File::options().write(true).open(path).expect("file").set_modified(when).expect("set the time");
    }

    #[test]
    fn a_changed_file_gets_a_new_hash_whether_or_not_the_old_one_was_kept() {
        let t = TempDir::new("fingerprint");
        let file = t.path().join("p.png");
        std::fs::write(&file, b"abc").expect("file");
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(of_file(&file).expect("hash"), abc, "the published SHA-256 of abc");
        // Just written: the same size and, it may be, the same time.
        std::fs::write(&file, b"abd").expect("change at once");
        let abd = of_file(&file).expect("hash");
        assert_ne!(abd, abc);
        set_age(&file, 60);
        assert_eq!(of_file(&file).expect("hash"), abd, "hashed and kept");
        assert!(cache().contains_key(&file));
        std::fs::write(&file, b"abc").expect("change it back");
        set_age(&file, 30);
        assert_eq!(of_file(&file).expect("hash"), abc, "the same size, another time");
        forget_under(t.path());
        assert!(!cache().contains_key(&file));
        std::fs::remove_file(&file).expect("remove");
        assert!(of_file(&file).is_err(), "a file that is gone has no hash");
    }
}
