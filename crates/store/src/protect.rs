//! Password-protected sections (issue #523).
//!
//! A protected section keeps everything in it (its pages, their pictures, ink, attachments and
//! saved versions, and any subpages) in one sealed file, `_protected.ncsafe`, beside its
//! `_node.toml`, which says `protected = true`. While the section is locked nothing else is in
//! its folder, so nothing that reads the folder (the tree, search, export, backups, another
//! program) finds anything readable in it.
//!
//! Unlocking takes the section's content out of the sealed file into the folder, where it is
//! edited as any other section's. Locking seals the folder's content again, checks that the
//! sealed file opens, and deletes the plain files. The sealed file is kept while the section is
//! unlocked, so a section unlocked and never locked again (the program stopped) still has it.
//!
//! The password is turned into a key with Argon2id and the content sealed with
//! XChaCha20-Poly1305. The key is held only in memory, by whoever unlocked the section, and
//! cleared from memory when it is dropped. Files deleted from a disk may still be recovered from
//! it by tools made for that, as with any deleted file: locking is not a secure erase.
//!
//! A mark file, `_protected.open`, says the section is not locked. It reads `opening` while the
//! content is being taken out, `open` once it is all out, and `sealed` once the content has been
//! sealed again and the plain files are being deleted. The sealed file is synced to disk before
//! the `sealed` mark is written, and the mark is synced too, so the mark never reaches the disk
//! ahead of the sealed content it stands for. A section found `opening` or `sealed` (the program
//! stopped part way) is tidied without its password when its sealed file is present and its
//! header reads whole: the sealed file holds all of it. When the sealed file is missing or
//! damaged the plain files are kept and the mark is put back to `open`. A section found `open`
//! needs its password to be sealed again, since what was written into it since it was unlocked
//! is only in the plain files.

use crate::error::{Result, StoreError};
use crate::tree::{self, read_node};
use notecraft_model::{NodeKind, kv};
use std::fs;
use std::path::{Path, PathBuf};

/// The sealed file a protected section keeps its content in.
pub const SEALED: &str = "_protected.ncsafe";
/// The mark that says a protected section is not locked.
pub const OPEN_MARK: &str = "_protected.open";
/// The key in `_node.toml` that says a section is protected.
const KEY: &str = "protected";
/// What a locked section's folder holds. Anything else in it is content.
const KEPT: [&str; 3] = ["_node.toml", SEALED, OPEN_MARK];
/// What `StoreError::Invalid` says when the password does not open the section.
const WRONG_PASSWORD: &str = "that password does not open this section";
/// What `StoreError::Invalid` says when a change is asked of a locked section.
const LOCKED: &str = "this section is locked with a password; unlock it first";

/// Whether a protected section is open to read and change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Locked,
    Unlocked,
}

/// Whether this error says the password was wrong.
pub fn is_wrong_password(e: &StoreError) -> bool {
    matches!(e, StoreError::Invalid(m) if m == WRONG_PASSWORD)
}

/// Whether this error says the section is locked.
pub fn is_locked_error(e: &StoreError) -> bool {
    matches!(e, StoreError::Invalid(m) if m == LOCKED)
}

/// Whether `section`'s `_node.toml` says it is protected.
pub fn is_protected(section: &Path) -> bool {
    fs::read_to_string(section.join("_node.toml")).is_ok_and(|t| kv::parse(&t).get(KEY).is_some_and(|v| v.trim() == "true"))
}

fn mark(section: &Path) -> Option<String> {
    fs::read_to_string(section.join(OPEN_MARK)).ok().map(|m| m.trim().to_string())
}

/// Whether a protected section is locked or unlocked; `None` for one that is not protected.
pub fn state(section: &Path) -> Option<State> {
    is_protected(section).then(|| open_or_locked(section))
}

/// The same, for a folder whose `_node.toml` has been read already.
pub(crate) fn state_in(section: &Path, node: &std::collections::HashMap<String, String>) -> Option<State> {
    node.get(KEY).is_some_and(|v| v.trim() == "true").then(|| open_or_locked(section))
}

fn open_or_locked(section: &Path) -> State {
    if mark(section).as_deref() == Some("open") { State::Unlocked } else { State::Locked }
}

/// Whether `dir` is or holds a section that may have readable content of a protected one: it is
/// unlocked, or part way through locking or unlocking, which [`state`] calls locked. The mark is
/// the last thing to go when a section is locked. Every folder is looked at, as it is on disk now
/// and whatever it says it is: one put there by hand, or whose file is damaged, counts too. So
/// does what cannot be looked at. Only the app's own folders are left out, the many old versions
/// of pages among them, and pages' attachments. A mark left behind in a section with no password
/// and no sealed file says nothing.
pub(crate) fn may_be_open_in(dir: &Path) -> bool {
    use std::io::ErrorKind::NotFound;
    let absent = |name: &str| matches!(fs::symlink_metadata(dir.join(name)), Err(e) if e.kind() == NotFound);
    if !absent(OPEN_MARK) && !(read_node(dir).is_some_and(|n| n.protected.is_none()) && absent(SEALED)) {
        return true;
    }
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => return e.kind() != NotFound,
    };
    // A folder of attachments with a node file is one that somebody made a section of.
    let left_out = |name: &std::ffi::OsStr| name == ".notecraft" || (crate::page::is_page_assets(dir, name) && absent("assets/_node.toml"));
    for entry in entries {
        match entry.and_then(|e| Ok((e.file_type()?.is_dir() && !left_out(&e.file_name())).then(|| e.path()))) {
            Ok(Some(folder)) if may_be_open_in(&folder) => return true,
            Err(e) if e.kind() != NotFound => return true,
            _ => {}
        }
    }
    false
}

/// The protected section `path` is in, or is: the nearest folder at or above it that is one.
pub fn section_of(path: &Path) -> Option<PathBuf> {
    path.ancestors().find(|dir| is_protected(dir)).map(Path::to_path_buf)
}

/// Whether `path` is, or is inside, a locked section.
pub fn is_locked_inside(path: &Path) -> bool {
    section_of(path).is_some_and(|s| state(&s) == Some(State::Locked))
}

/// Refuses a change at `path` while it is in a locked section: nothing may be written there but
/// the sealed file.
pub fn refuse_if_locked(path: &Path) -> Result<()> {
    if is_locked_inside(path) { Err(StoreError::invalid(LOCKED)) } else { Ok(()) }
}

/// Every protected section under `root` (a notebook or a folder of them), at any depth.
pub fn protected_sections(root: &Path) -> Vec<PathBuf> {
    protected_in(tree::load_tree(root).as_slice())
}

/// Every protected section among `nodes` and below them, as the tree has them. No file is read.
pub fn protected_in(nodes: &[tree::Node]) -> Vec<PathBuf> {
    fn walk(node: &tree::Node, out: &mut Vec<PathBuf>) {
        if node.info.kind == NodeKind::Section && node.info.protected.is_some() {
            out.push(node.path.clone());
        }
        for child in &node.children {
            walk(child, out);
        }
    }
    let mut out = Vec::new();
    for node in nodes {
        walk(node, &mut out);
    }
    out
}

/// What [`recover_in`] found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recovered {
    /// The sections left unlocked, whose password is needed to seal what was written into them.
    pub open: Vec<PathBuf>,
    /// The sections that were part way and were tidied: the tree is to read these again. With none,
    /// nothing on disk was changed.
    pub changed: Vec<PathBuf>,
}

/// After the program stopped with sections unlocked (issue #523): every protected section under
/// `root` that was part way through unlocking or locking is locked again, since its sealed file
/// holds all of it. Returns the sections left unlocked, whose password is needed to seal what
/// was written into them.
pub fn recover(root: &Path) -> Vec<PathBuf> {
    recover_in(tree::load_tree(root).as_slice()).open
}

/// [`recover`] for notebooks already in memory: only the marks of their protected sections are read.
pub fn recover_in(notebooks: &[tree::Node]) -> Recovered {
    let mut found = Recovered::default();
    for section in protected_in(notebooks) {
        match mark(&section).as_deref() {
            // The tree may be older than the folder: a password taken away since, or a mark a sync
            // tool brought back, must not cost the only copy of the pages.
            Some(_) if !is_protected(&section) => {}
            Some("open") => found.open.push(section),
            // Part way through locking or unlocking. The plain files go only when the
            // sealed file is there and its header reads whole; a power cut can leave the
            // mark on disk ahead of the sealed content, and then the plain files are the
            // only copy there is.
            Some(_) if sealed_file_ok(&section) => {
                if let Err(e) = tidy(&section) {
                    log::warn!("could not finish locking {}: {e}", section.display());
                }
                // Even when it could not be finished, some of it may be gone.
                found.changed.push(section);
            }
            Some(_) => {
                log::warn!("the sealed file of {} is missing or damaged; its plain files were kept and it was left open", section.display());
                match set_mark(&section, "open") {
                    Ok(()) => found.open.push(section.clone()),
                    Err(e) => log::warn!("could not mark {} open: {e}", section.display()),
                }
                // Even when it could not be finished, some of it may be gone.
                found.changed.push(section);
            }
            None => {}
        }
    }
    found
}

/// Whether the section's sealed file is present, non-empty, and starts with a whole
/// envelope header. No password is needed to tell that much.
fn sealed_file_ok(section: &Path) -> bool {
    fs::read(section.join(SEALED)).is_ok_and(|sealed| crypto::header_parses(&sealed))
}

/// A section's content: every file and folder in it but the ones a locked section keeps.
fn content(section: &Path) -> Result<Vec<fs::DirEntry>> {
    let entries = fs::read_dir(section).map_err(|e| StoreError::io("read", section, e))?;
    let mut out = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| StoreError::io("read", section, e))?;
        if !KEPT.iter().any(|kept| entry.file_name() == *kept) {
            out.push(entry);
        }
    }
    Ok(out)
}

/// Deletes the section's plain content and its mark, leaving it locked. Only safe once the
/// sealed file holds all of it, so it refuses when the sealed file is missing, empty, or
/// its header does not read whole.
fn tidy(section: &Path) -> Result<()> {
    if !sealed_file_ok(section) {
        return Err(StoreError::invalid("the sealed section is missing or damaged; its plain files were kept"));
    }
    for entry in content(section)? {
        // Preserve the previous recovery policy for artifacts already present in a sealed section.
        // New archives refuse unexpected reserved-prefix entries before reaching cleanup.
        if entry.file_name().to_string_lossy().starts_with(SEALED) {
            continue;
        }
        let path = entry.path();
        let gone = if path.is_dir() { crate::ops::remove_tree(&path) } else { fs::remove_file(&path) };
        gone.map_err(|e| StoreError::io("delete", &path, e))?;
    }
    remove_mark(section)?;
    crate::page::sync_dir(section)
}

/// Writes the mark durably, through the same synced staging write as a page save, so a
/// `sealed` mark cannot reach the disk ahead of the sealed file it stands for.
fn set_mark(section: &Path, value: &str) -> Result<()> {
    crate::page::write_atomic(&section.join(OPEN_MARK), value)
}

fn remove_mark(section: &Path) -> Result<()> {
    let file = section.join(OPEN_MARK);
    match fs::remove_file(&file) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(StoreError::io("delete", &file, e)),
        _ => Ok(()),
    }
}

/// Sets or clears `protected` in the section's `_node.toml`, keeping every other line.
fn set_protected(section: &Path, on: bool) -> Result<()> {
    let file = section.join("_node.toml");
    let text = fs::read_to_string(&file).map_err(|e| StoreError::io("read", &file, e))?;
    let kept: String = text.lines().filter(|l| l.split_once('=').is_none_or(|(key, _)| key.trim() != KEY)).map(|l| format!("{l}\n")).collect();
    let out = if on { format!("{kept}{KEY} = true\n") } else { kept };
    crate::page::write_atomic(&file, &out)
}

fn section_only(section: &Path) -> Result<()> {
    if read_node(section).is_some_and(|n| n.kind == NodeKind::Section) {
        Ok(())
    } else {
        Err(StoreError::invalid("only a section can be protected with a password"))
    }
}

fn check_password(password: &str) -> Result<()> {
    if password.is_empty() { Err(StoreError::invalid("a password cannot be empty")) } else { Ok(()) }
}

/// Packs the section's content into one archive: for each folder and file, a kind byte (`d` or
/// `f`), its path in the section (with `/`) as a length and UTF-8, and for a file its length and
/// bytes. Refuse links, special entries, and unpublished ink staging before changing the sealed
/// copy or removing anything: the archive cannot restore those entries.
fn pack(section: &Path) -> Result<zeroize::Zeroizing<Vec<u8>>> {
    fn put(out: &mut Vec<u8>, kind: u8, name: &str, bytes: Option<&[u8]>) {
        out.push(kind);
        out.extend_from_slice(&(name.len() as u32).to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        if let Some(bytes) = bytes {
            out.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
            out.extend_from_slice(bytes);
        }
    }
    // The archive must round-trip every component exactly; replacing an invalid name
    // with a display label can collapse two different entries into one.
    fn entry_name<'a>(name: &'a std::ffi::OsStr, path: &Path) -> Result<&'a str> {
        name.to_str()
            .filter(|name| !name.is_empty() && *name != "." && *name != ".." && !name.contains(['/', '\\', ':']))
            .ok_or_else(|| StoreError::invalid(format!("{} has a name that cannot be sealed; its files were kept", path.display())))
    }
    fn unsupported(path: &Path) -> StoreError {
        StoreError::invalid(format!("the section cannot be sealed because {} is a link or special entry; its files were kept", path.display()))
    }
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<u8>, in_assets: bool) -> Result<()> {
        let mut entries: Vec<fs::DirEntry> = fs::read_dir(dir)
            .map_err(|e| StoreError::io("read", dir, e))?
            .collect::<std::io::Result<_>>()
            .map_err(|e| StoreError::io("read", dir, e))?;
        entries.sort_by_key(fs::DirEntry::file_name);
        for entry in entries {
            let name = entry.file_name();
            let kind = entry.file_type().map_err(|e| StoreError::io("read", &entry.path(), e))?;
            // A staging file is a write that never finished, not content to seal.
            if kind.is_file() && name.to_str().is_some_and(crate::page::is_write_staging_name) {
                continue;
            }
            if crate::page::is_ink_staging_dir(dir, &name, kind.is_dir(), in_assets) {
                return Err(StoreError::invalid(format!(
                    "the section cannot be sealed while unpublished ink remains at {}; its files were kept",
                    entry.path().display()
                )));
            }
            let child_in_assets = in_assets || (kind.is_dir() && crate::page::is_page_assets(dir, &name));
            let name = entry_name(&name, &entry.path())?;
            let path = if prefix.is_empty() { name.to_string() } else { format!("{prefix}/{name}") };
            if kind.is_dir() {
                put(out, b'd', &path, None);
                walk(&entry.path(), &path, out, child_in_assets)?;
            } else if kind.is_file() {
                let bytes = zeroize::Zeroizing::new(fs::read(entry.path()).map_err(|e| StoreError::io("read", &entry.path(), e))?);
                put(out, b'f', &path, Some(&bytes));
            } else {
                return Err(unsupported(&entry.path()));
            }
        }
        Ok(())
    }
    let mut out = zeroize::Zeroizing::new(b"NCPACK1\0".to_vec());
    for entry in content(section)? {
        let path = entry.path();
        let kind = entry.file_type().map_err(|e| StoreError::io("read", &path, e))?;
        let file_name = entry.file_name();
        let name = entry_name(&file_name, &path)?;
        // A staging file is a write that never finished, not content to seal.
        if kind.is_file() && crate::page::is_write_staging_name(name) {
            continue;
        }
        if name.starts_with(SEALED) {
            return Err(StoreError::invalid(format!(
                "the section cannot be sealed because {} uses a reserved name; its files were kept",
                path.display()
            )));
        }
        if kind.is_dir() {
            put(&mut out, b'd', name, None);
            walk(&path, name, &mut out, false)?;
        } else if kind.is_file() {
            let bytes = zeroize::Zeroizing::new(fs::read(&path).map_err(|e| StoreError::io("read", &path, e))?);
            put(&mut out, b'f', name, Some(&bytes));
        } else {
            return Err(unsupported(&path));
        }
    }
    Ok(out)
}

/// Writes an archive's folders and files into the section. A path that would leave the section,
/// or name one of the files a locked section keeps, is refused before anything is written.
fn unpack(section: &Path, archive: &[u8]) -> Result<()> {
    let bad = || StoreError::invalid("the sealed section is damaged");
    let mut entries: Vec<(u8, &str, Option<&[u8]>)> = Vec::new();
    let mut rest = archive.strip_prefix(b"NCPACK1\0").ok_or_else(bad)?;
    while let Some((&kind, after)) = rest.split_first() {
        let (len, after) = after.split_first_chunk::<4>().ok_or_else(bad)?;
        let len = u32::from_le_bytes(*len) as usize;
        let (name, after) = after.split_at_checked(len).ok_or_else(bad)?;
        let name = std::str::from_utf8(name).map_err(|_| bad())?;
        let safe = !name.is_empty()
            && name.split('/').all(|part| !part.is_empty() && part != "." && part != ".." && !part.contains(['\\', ':']))
            && !KEPT.contains(&name)
            && !name.starts_with(SEALED);
        if !safe {
            return Err(bad());
        }
        match kind {
            b'd' => {
                entries.push((kind, name, None));
                rest = after;
            }
            b'f' => {
                let (size, after) = after.split_first_chunk::<8>().ok_or_else(bad)?;
                let size = usize::try_from(u64::from_le_bytes(*size)).map_err(|_| bad())?;
                let (bytes, after) = after.split_at_checked(size).ok_or_else(bad)?;
                entries.push((kind, name, Some(bytes)));
                rest = after;
            }
            _ => return Err(bad()),
        }
    }
    for (kind, name, bytes) in entries {
        let path = section.join(name);
        match bytes {
            None if kind == b'd' => fs::create_dir_all(&path).map_err(|e| StoreError::io("create", &path, e))?,
            Some(bytes) => {
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent).map_err(|e| StoreError::io("create", parent, e))?;
                }
                fs::write(&path, bytes).map_err(|e| StoreError::io("write", &path, e))?;
            }
            None => {}
        }
    }
    Ok(())
}

/// The key a section was unlocked with, held in memory to lock it again. Cleared when dropped.
pub struct Key(crypto::Key);

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Key(..)")
    }
}

fn read_sealed(section: &Path) -> Result<Vec<u8>> {
    let file = section.join(SEALED);
    fs::read(&file).map_err(|e| StoreError::io("read", &file, e))
}

/// Seals the archive into the section's sealed file: written beside it first under a
/// unique staging name, synced to disk, read back and opened, and only then put in its
/// place and the folder synced. Nothing deletes the plain files until this has
/// returned, so the sealed copy is durable before it is the only copy.
fn write_sealed(section: &Path, key: &crypto::Key, archive: &[u8]) -> Result<()> {
    let sealed = crypto::seal(key, archive)?;
    let file = section.join(SEALED);
    let tmp = crate::page::stage_bytes(section, &format!("{SEALED}.tmp-write-"), &sealed)?;
    let written = (|| {
        let back = fs::read(&tmp).map_err(|e| StoreError::io("read", &tmp, e))?;
        if crypto::open(key, &back).ok().is_none_or(|opened| opened.as_slice() != archive) {
            return Err(StoreError::invalid("the sealed section did not read back whole; it was not locked"));
        }
        crate::page::replace_staged(&tmp, &file)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

/// Protects a section with a password and locks it (issue #523). Everything in it is sealed and
/// the plain files deleted.
pub fn protect(section: &Path, password: &str) -> Result<()> {
    section_only(section)?;
    check_password(password)?;
    if is_protected(section) {
        return Err(StoreError::invalid("this section already has a password"));
    }
    let key = crypto::Key::new(password)?;
    let archive = pack(section)?;
    // Marked unlocked first, so a stop part way leaves a section that asks to be locked rather
    // than one that says it is locked with its plain files still there.
    set_mark(section, "open")?;
    write_sealed(section, &key, &archive)?;
    set_protected(section, true)?;
    set_mark(section, "sealed")?;
    tidy(section)
}

/// Unlocks a locked section with its password: its content is taken out of the sealed file into
/// its folder. Returns the key to lock it with again.
pub fn unlock(section: &Path, password: &str) -> Result<Key> {
    match state(section) {
        None => return Err(StoreError::invalid("this section has no password")),
        Some(State::Unlocked) => return Err(StoreError::invalid("this section is already unlocked")),
        Some(State::Locked) => {}
    }
    let sealed = read_sealed(section)?;
    let key = crypto::Key::derive(password, &sealed)?;
    let archive = crypto::open(&key, &sealed)?;
    // Whatever a stop part way through left is the sealed file's content again.
    tidy(section)?;
    set_mark(section, "opening")?;
    if let Err(e) = unpack(section, &archive) {
        let _ = tidy(section);
        return Err(e);
    }
    set_mark(section, "open")?;
    Ok(Key(key))
}

/// Locks an unlocked section with the key it was unlocked with: its content is sealed again and
/// the plain files deleted.
pub fn lock(section: &Path, key: &Key) -> Result<()> {
    if state(section) != Some(State::Unlocked) {
        return Err(StoreError::invalid("this section is not unlocked"));
    }
    // The key must still open the sealed file: a section whose password was changed elsewhere is
    // not sealed with the old one.
    crypto::open(&key.0, &read_sealed(section)?)?;
    write_sealed(section, &key.0, &pack(section)?)?;
    set_mark(section, "sealed")?;
    tidy(section)
}

/// Locks an unlocked section with its password, for one left unlocked when the program stopped.
pub fn lock_with_password(section: &Path, password: &str) -> Result<()> {
    if state(section) != Some(State::Unlocked) {
        return Err(StoreError::invalid("this section is not unlocked"));
    }
    let key = crypto::Key::derive(password, &read_sealed(section)?)?;
    lock(section, &Key(key))
}

/// Changes a section's password. The old one must open it. A locked section stays locked; an
/// unlocked one is sealed with the new password as it is now and stays unlocked, and the key to
/// lock it with is returned.
pub fn change_password(section: &Path, old: &str, new: &str) -> Result<Option<Key>> {
    check_password(new)?;
    let was = state(section).ok_or_else(|| StoreError::invalid("this section has no password"))?;
    let sealed = read_sealed(section)?;
    let old_key = crypto::Key::derive(old, &sealed)?;
    let archive = crypto::open(&old_key, &sealed)?;
    let key = crypto::Key::new(new)?;
    match was {
        State::Locked => {
            write_sealed(section, &key, &archive)?;
            Ok(None)
        }
        State::Unlocked => {
            write_sealed(section, &key, &pack(section)?)?;
            Ok(Some(Key(key)))
        }
    }
}

/// Takes a section's password away: it is unlocked if it is locked, and then kept as an
/// ordinary section, with its sealed file deleted.
pub fn unprotect(section: &Path, password: &str) -> Result<()> {
    if state(section) == Some(State::Locked) {
        unlock(section, password)?;
    } else {
        let sealed = read_sealed(section)?;
        crypto::open(&crypto::Key::derive(password, &sealed)?, &sealed)?;
    }
    set_protected(section, false)?;
    let file = section.join(SEALED);
    fs::remove_file(&file).map_err(|e| StoreError::io("delete", &file, e))?;
    remove_mark(section)
}

#[cfg(not(target_arch = "wasm32"))]
mod crypto {
    //! The sealed file: `NCSAFE1\0`, a version byte, Argon2id's memory (KiB), passes and lanes as
    //! little-endian u32s, a 16-byte salt and a 24-byte nonce, then the XChaCha20-Poly1305
    //! ciphertext. The header is the cipher's associated data, so it cannot be changed unseen.

    use super::{StoreError, WRONG_PASSWORD};
    use crate::error::Result;
    use chacha20poly1305::aead::rand_core::RngCore;
    use chacha20poly1305::aead::{Aead, KeyInit, OsRng, Payload};
    use chacha20poly1305::{XChaCha20Poly1305, XNonce};
    use zeroize::Zeroizing;

    const MAGIC: &[u8; 8] = b"NCSAFE1\0";
    const VERSION: u8 = 1;
    const HEADER: usize = 8 + 1 + 12 + 16 + 24;
    /// Argon2id's cost: 64 MiB of memory and three passes, one lane. Tests use a small cost, so
    /// they run quickly; a sealed file says its own cost, so either opens.
    #[cfg(not(test))]
    const COST: (u32, u32, u32) = (64 * 1024, 3, 1);
    #[cfg(test)]
    const COST: (u32, u32, u32) = (64, 1, 1);
    /// The most a sealed file may ask for, so a damaged or made-up file cannot ask for more
    /// memory or time than the program has.
    const MOST: (u32, u32, u32) = (1024 * 1024, 64, 16);

    pub struct Key {
        key: Zeroizing<[u8; 32]>,
        salt: [u8; 16],
        cost: (u32, u32, u32),
    }

    fn derive(password: &str, salt: &[u8; 16], cost: (u32, u32, u32)) -> Result<Zeroizing<[u8; 32]>> {
        let params = argon2::Params::new(cost.0, cost.1, cost.2, Some(32))
            .map_err(|e| StoreError::invalid(format!("the password settings are not valid: {e}")))?;
        let argon = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
        let mut key = Zeroizing::new([0u8; 32]);
        argon
            .hash_password_into(password.as_bytes(), salt, key.as_mut())
            .map_err(|e| StoreError::invalid(format!("the key could not be made: {e}")))?;
        Ok(key)
    }

    fn damaged() -> StoreError {
        StoreError::invalid("the sealed section is damaged or was not made by NoteCraft")
    }

    /// Whether `sealed` starts with a whole envelope header and holds at least a
    /// cipher tag after it, with password settings inside the accepted bounds.
    /// This needs no password and proves nothing about the content; it only tells
    /// a sealed file that was written whole from one a power cut left empty or
    /// cut short.
    pub fn header_parses(sealed: &[u8]) -> bool {
        let Some(header) = sealed.get(..HEADER) else { return false };
        if &header[..8] != MAGIC || header[8] != VERSION || sealed.len() <= HEADER + 16 {
            return false;
        }
        let word = |at: usize| header.get(at..at + 4).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes);
        match (word(9), word(13), word(17)) {
            (Some(memory), Some(passes), Some(lanes)) => {
                memory > 0 && memory <= MOST.0 && passes > 0 && passes <= MOST.1 && lanes > 0 && lanes <= MOST.2
            }
            _ => false,
        }
    }

    impl Key {
        /// A new key for `password`, with a salt of its own.
        pub fn new(password: &str) -> Result<Key> {
            let mut salt = [0u8; 16];
            OsRng.fill_bytes(&mut salt);
            Ok(Key { key: derive(password, &salt, COST)?, salt, cost: COST })
        }

        /// The key `password` gives for a sealed file, with its salt and cost.
        pub fn derive(password: &str, sealed: &[u8]) -> Result<Key> {
            let header = sealed.get(..HEADER).ok_or_else(damaged)?;
            if &header[..8] != MAGIC || header[8] != VERSION {
                return Err(damaged());
            }
            let word = |at: usize| header.get(at..at + 4).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes).ok_or_else(damaged);
            let cost = (word(9)?, word(13)?, word(17)?);
            if cost.0 > MOST.0 || cost.1 > MOST.1 || cost.2 > MOST.2 {
                return Err(damaged());
            }
            let salt: [u8; 16] = header[21..37].try_into().map_err(|_| damaged())?;
            Ok(Key { key: derive(password, &salt, cost)?, salt, cost })
        }
    }

    /// Seals `plain` with a fresh nonce.
    pub fn seal(key: &Key, plain: &[u8]) -> Result<Vec<u8>> {
        let cipher = XChaCha20Poly1305::new(key.key.as_ref().into());
        let mut nonce = [0u8; 24];
        OsRng.fill_bytes(&mut nonce);
        let mut out = Vec::with_capacity(HEADER + plain.len() + 16);
        out.extend_from_slice(MAGIC);
        out.push(VERSION);
        for n in [key.cost.0, key.cost.1, key.cost.2] {
            out.extend_from_slice(&n.to_le_bytes());
        }
        out.extend_from_slice(&key.salt);
        out.extend_from_slice(&nonce);
        let sealed = cipher
            .encrypt(XNonce::from_slice(&nonce), Payload { msg: plain, aad: &out })
            .map_err(|_| StoreError::invalid("the section could not be sealed"))?;
        out.extend_from_slice(&sealed);
        Ok(out)
    }

    /// Opens a sealed file with `key`. A key that does not open it is a wrong password.
    pub fn open(key: &Key, sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
        let (header, body) = sealed.split_at_checked(HEADER).ok_or_else(damaged)?;
        if header[21..37] != key.salt {
            return Err(StoreError::invalid(WRONG_PASSWORD));
        }
        let cipher = XChaCha20Poly1305::new(key.key.as_ref().into());
        cipher
            .decrypt(XNonce::from_slice(&header[37..]), Payload { msg: body, aad: header })
            .map(Zeroizing::new)
            .map_err(|_| StoreError::invalid(WRONG_PASSWORD))
    }
}

#[cfg(target_arch = "wasm32")]
mod crypto {
    //! The web build keeps its notebooks in the browser and has no section passwords.

    use super::StoreError;
    use crate::error::Result;
    use zeroize::Zeroizing;

    pub struct Key;

    fn missing() -> StoreError {
        StoreError::invalid("section passwords are not available here")
    }

    /// The same header shape check as the native build, so recovery can still tell
    /// a whole sealed file from an empty or cut-short one.
    pub fn header_parses(sealed: &[u8]) -> bool {
        const HEADER: usize = 8 + 1 + 12 + 16 + 24;
        sealed.len() > HEADER + 16 && &sealed[..8] == b"NCSAFE1\0" && sealed[8] == 1
    }

    impl Key {
        pub fn new(_password: &str) -> Result<Key> {
            Err(missing())
        }

        pub fn derive(_password: &str, _sealed: &[u8]) -> Result<Key> {
            Err(missing())
        }
    }

    pub fn seal(_key: &Key, _plain: &[u8]) -> Result<Vec<u8>> {
        Err(missing())
    }

    pub fn open(_key: &Key, _sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
        Err(missing())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;
    use crate::{PageFormat, Settings, ops, page};

    const SECRET: &str = "Margarine-ostrich-quill";

    /// A notebook with a section holding a page (with a picture and a subpage) whose text has
    /// `SECRET` in it, in `format`.
    fn notebook(t: &TempDir, format: PageFormat) -> (PathBuf, PathBuf, PathBuf) {
        let settings = Settings::at(t.path().join("settings.toml"));
        let book = ops::create_notebook(t.path(), "Book", Some(format), &settings).expect("notebook");
        let section = ops::create_node(&book, "Private", NodeKind::Section, Some(format), &settings).expect("section");
        let page = ops::create_node(&section, "Diary", NodeKind::Page, Some(format), &settings).expect("page");
        add(&page, format, &format!("Today: {SECRET}."));
        fs::create_dir_all(page.join("assets")).expect("assets");
        fs::write(page.join("assets").join("photo.png"), format!("picture of {SECRET}")).expect("picture");
        ops::create_node(&page, "Inner", NodeKind::Page, Some(format), &settings).expect("subpage");
        (book, section, page)
    }

    /// Adds a paragraph to a page, saved as the window saves it (an earlier version is kept).
    fn add(page: &Path, format: PageFormat, words: &str) {
        let body = page::load_page(page).expect("load").body;
        let more = match format {
            PageFormat::Html => format!("{}<p>{words}</p>\n", body.trim_end()),
            PageFormat::Cmgfm => format!("{}\n\n{words}\n", body.trim_end()),
        };
        page::save_body(page, &more).expect("save");
    }

    /// Every file under `dir` whose bytes hold `SECRET`.
    fn readable(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            for entry in fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = entry.path();
                if p.is_dir() {
                    stack.push(p);
                } else if fs::read(&p).is_ok_and(|b| b.windows(SECRET.len()).any(|w| w == SECRET.as_bytes())) {
                    out.push(p);
                }
            }
        }
        out
    }

    #[test]
    fn a_locked_section_holds_nothing_readable_and_opens_only_with_its_password() {
        for format in PageFormat::ALL {
            let t = TempDir::new("protect-lock");
            let (book, section, page) = notebook(&t, format);
            protect(&section, "hunter2").expect("protect");
            assert_eq!(state(&section), Some(State::Locked));
            assert!(readable(&book).is_empty(), "{format:?}: {:?}", readable(&book));
            let mut left: Vec<String> =
                fs::read_dir(&section).expect("dir").flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            left.sort();
            assert_eq!(left, ["_node.toml", SEALED]);
            assert!(tree::load_tree(&section).is_some_and(|n| n.children.is_empty()));
            assert!(crate::search::search(&book, SECRET, 10).is_empty());

            let wrong = unlock(&section, "hunter3").expect_err("wrong password");
            assert!(is_wrong_password(&wrong), "{wrong}");
            assert_eq!(state(&section), Some(State::Locked));

            // Reopened, as after the program starts again: only the password is needed.
            let key = unlock(&section, "hunter2").expect("unlock");
            assert_eq!(state(&section), Some(State::Unlocked));
            assert!(page::load_page(&page).expect("page").body.contains(SECRET));
            assert!(page.join("assets").join("photo.png").is_file());
            add(&page, format, "And later: tapioca.");
            lock(&section, &key).expect("lock");
            assert!(readable(&book).is_empty());
            assert!(!page.exists());

            let _key = unlock(&section, "hunter2").expect("unlock again");
            let body = page::load_page(&page).expect("page").body;
            assert!(body.contains(SECRET) && body.contains("tapioca"), "{format:?}: {body}");
            assert_eq!(tree::load_tree(&section).map(|n| n.count()), Some(3), "the section, its page and the subpage");
        }
    }

    #[test]
    fn locking_keeps_unpublished_ink_out_of_the_restorable_section() {
        let t = TempDir::new("protect-private-stage");
        let (_, section, page) = notebook(&t, PageFormat::Html);
        protect(&section, "furniture").expect("protect");
        let key = unlock(&section, "furniture").expect("unlock");
        let original = fs::read(section.join(SEALED)).expect("original sealed copy");
        let pending = page.join(".notecraft/ink-stage-pending");
        fs::create_dir_all(&pending).expect("writer staging");
        fs::write(pending.join("ink.svg"), b"unpublished").expect("staged drawing");
        let site = page.join("assets/site");
        let asset = site.join(".notecraft/ink-stage-pending/asset");
        fs::create_dir_all(asset.parent().expect("attachment parent")).expect("ordinary attachment subtree");
        fs::write(site.join("index.html"), b"<p>attachment</p>").expect("a page-like attachment");
        fs::write(&asset, b"ordinary attachment").expect("attachment bytes");

        let failure = lock(&section, &key).expect_err("private staging must not be packed");
        assert!(failure.to_string().contains("unpublished ink"));
        assert_eq!(state(&section), Some(State::Unlocked));
        assert_eq!(fs::read(section.join(SEALED)).expect("sealed copy remains"), original);
        assert_eq!(fs::read(pending.join("ink.svg")).expect("private source remains"), b"unpublished");
        assert_eq!(fs::read(&asset).expect("ordinary asset stays"), b"ordinary attachment");

        fs::remove_dir_all(&pending).expect("writer cleaned up staging");
        lock(&section, &key).expect("lock when only committed content remains");
        assert_eq!(state(&section), Some(State::Locked));
        let _ = unlock(&section, "furniture").expect("unlock after normal lock");
        assert_eq!(fs::read(asset).expect("ordinary attachment survives"), b"ordinary attachment");
        assert!(!pending.exists(), "unpublished ink was not restored");
    }

    #[cfg(unix)]
    #[test]
    fn a_section_with_links_cannot_be_sealed() {
        use std::os::unix::fs::symlink;

        let t = TempDir::new("protect-links");
        let (_, section, page) = notebook(&t, PageFormat::Html);
        let outside = t.path().join("outside");
        fs::create_dir(&outside).expect("outside folder");
        let file = outside.join("plain.txt");
        fs::write(&file, b"outside").expect("outside bytes");
        let page_before = page::load_page(&page).expect("page").body;

        let root_link = section.join("outside-file");
        symlink(&file, &root_link).expect("root link");
        let err = protect(&section, "furniture").expect_err("a linked file is not section content");
        assert!(err.to_string().contains("link or special entry"));
        assert_eq!(state(&section), None);
        assert!(!section.join(SEALED).exists());
        assert!(!section.join(OPEN_MARK).exists());
        assert_eq!(fs::read_link(&root_link).expect("link retained"), file);
        fs::remove_file(&root_link).expect("unlink fixture");

        protect(&section, "furniture").expect("protect without links");
        let key = unlock(&section, "furniture").expect("unlock");
        let original = fs::read(section.join(SEALED)).expect("original sealed copy");
        for (target, link) in [
            (outside.clone(), section.join("outside-folder")),
            (file.clone(), page.join("assets/outside-file")),
            (outside.join("missing"), page.join("assets/dangling")),
        ] {
            symlink(&target, &link).expect("link fixture");
            let err = lock(&section, &key).expect_err("do not follow or silently omit links");
            assert!(err.to_string().contains("link or special entry"), "{err}");
            assert_eq!(fs::read_link(&link).expect("link retained"), target);
            assert_eq!(state(&section), Some(State::Unlocked));
            assert_eq!(fs::read(section.join(SEALED)).expect("sealed copy retained"), original);
            fs::remove_file(&link).expect("unlink fixture");
        }

        assert_eq!(fs::read(&file).expect("outside bytes retained"), b"outside");
        lock(&section, &key).expect("lock when only regular content remains");
        let _key = unlock(&section, "furniture").expect("unlock regular content");
        assert_eq!(page::load_page(&page).expect("page survived").body, page_before);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn sealing_refuses_names_it_cannot_restore_without_touching_the_source() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let t = TempDir::new("protect-names");
        let (_, section, page) = notebook(&t, PageFormat::Html);
        let first = section.join(OsStr::from_bytes(b"file-\xff"));
        let second = section.join(OsStr::from_bytes(b"file-\xfe"));
        assert_ne!(first, second);
        assert_eq!(first.to_string_lossy(), second.to_string_lossy());
        fs::write(&first, b"first").expect("first fixture");
        fs::write(&second, b"second").expect("second fixture");

        let err = protect(&section, "furniture").expect_err("refuse ambiguous filenames");
        assert!(err.to_string().contains("name that cannot be sealed"), "{err}");
        assert_eq!(state(&section), None);
        assert!(!section.join(SEALED).exists());
        assert!(!section.join(OPEN_MARK).exists());
        assert_eq!(fs::read(&first).expect("first source intact"), b"first");
        assert_eq!(fs::read(&second).expect("second source intact"), b"second");

        let saved_first = section.join("café.txt");
        let saved_second = section.join("second.txt");
        fs::rename(&first, &saved_first).expect("rename without copying");
        fs::rename(&second, &saved_second).expect("rename second");
        protect(&section, "furniture").expect("valid file names");
        let key = unlock(&section, "furniture").expect("unlock valid file names");
        let sealed = fs::read(section.join(SEALED)).expect("original sealed copy");

        for path in [section.join("file:note"), page.join("assets").join(r"a\b")] {
            fs::write(&path, b"native name").expect("fixture");
            let err = lock(&section, &key).expect_err("name cannot be restored");
            assert!(err.to_string().contains("name that cannot be sealed"), "{err}");
            assert_eq!(state(&section), Some(State::Unlocked));
            assert_eq!(fs::read(section.join(SEALED)).expect("sealed copy retained"), sealed);
            assert_eq!(fs::read(&path).expect("fixture retained"), b"native name");
            fs::remove_file(path).expect("remove fixture");
        }

        lock(&section, &key).expect("lock only valid names");
        let _key = unlock(&section, "furniture").expect("unlock valid names");
        assert_eq!(fs::read(saved_first).expect("Unicode name round-trips"), b"first");
        assert_eq!(fs::read(saved_second).expect("second name round-trips"), b"second");
    }

    #[test]
    fn reserved_prefix_entries_prevent_protection_until_they_are_renamed() {
        let t = TempDir::new("protect-reserved-prefix");
        let (_, section, page) = notebook(&t, PageFormat::Html);
        let unexpected = section.join(format!("{SEALED}-notes.txt"));
        let normal = section.join("notes.txt");
        fs::write(&unexpected, b"section file").expect("root fixture");

        let err = protect(&section, "furniture").expect_err("must not report a successful lock");
        assert!(err.to_string().contains("uses a reserved name"), "{err}");
        assert_eq!(state(&section), None);
        assert!(!section.join(SEALED).exists());
        assert!(!section.join(OPEN_MARK).exists());
        assert_eq!(fs::read(&unexpected).expect("root file retained"), b"section file");
        fs::rename(&unexpected, &normal).expect("rename ordinary file");

        let nested = page.join("assets").join(format!("{SEALED}-notes.txt"));
        fs::write(&nested, b"nested attachment").expect("nested fixture");
        protect(&section, "furniture").expect("nested names are not reserved");
        assert!(!normal.exists());
        assert!(!nested.exists());
        let key = unlock(&section, "furniture").expect("unlock");
        assert_eq!(fs::read(&normal).expect("restored root file"), b"section file");
        assert_eq!(fs::read(&nested).expect("restored nested file"), b"nested attachment");

        let sealed = fs::read(section.join(SEALED)).expect("original sealed copy");
        for name in [format!("{SEALED}-new"), format!("{SEALED}.tmp-write")] {
            let path = section.join(name);
            fs::write(&path, b"do not discard").expect("reserved fixture");
            let err = lock(&section, &key).expect_err("reserved root must not be skipped or overwritten");
            assert!(err.to_string().contains("uses a reserved name"), "{err}");
            assert_eq!(state(&section), Some(State::Unlocked));
            assert_eq!(fs::read(section.join(SEALED)).expect("sealed copy retained"), sealed);
            assert_eq!(fs::read(&path).expect("reserved file retained"), b"do not discard");
            fs::remove_file(path).expect("remove fixture");
        }

        lock(&section, &key).expect("lock after removing fixtures");
        let _key = unlock(&section, "furniture").expect("unlock again");
        assert_eq!(fs::read(normal).expect("ordinary file retained"), b"section file");
        assert_eq!(fs::read(nested).expect("nested file retained"), b"nested attachment");
    }

    #[test]
    fn nothing_new_goes_into_a_locked_section() {
        for format in PageFormat::ALL {
            let t = TempDir::new("protect-guard");
            let (book, section, _) = notebook(&t, format);
            let other =
                ops::create_node(&book, "Open", NodeKind::Section, Some(format), &Settings::at(t.path().join("settings.toml"))).expect("section");
            let loose = ops::create_node(&other, "Loose", NodeKind::Page, Some(format), &Settings::at(t.path().join("settings.toml"))).expect("page");
            protect(&section, "pw").expect("protect");
            let made = ops::create_node(&section, "Sneaky", NodeKind::Page, Some(format), &Settings::at(t.path().join("settings.toml")));
            assert!(made.as_ref().is_err_and(is_locked_error), "{made:?}");
            assert!(ops::move_node(&loose, &section).is_err_and(|e| is_locked_error(&e)));
            assert!(ops::copy_node(&loose, &section).is_err_and(|e| is_locked_error(&e)));
            assert!(loose.is_dir());
        }
    }

    #[test]
    fn a_section_left_unlocked_is_found_and_locked_again() {
        for format in PageFormat::ALL {
            let t = TempDir::new("protect-recover");
            let (book, section, page) = notebook(&t, format);
            protect(&section, "pw").expect("protect");
            drop(unlock(&section, "pw").expect("unlock"));
            // The program stopped: the key is gone, the section is open.
            assert_eq!(recover(&book), std::slice::from_ref(&section));
            assert!(lock_with_password(&section, "nope").is_err_and(|e| is_wrong_password(&e)));
            lock_with_password(&section, "pw").expect("lock");
            assert!(readable(&book).is_empty());
            assert!(recover(&book).is_empty());

            // Stopped part way through unlocking: the sealed file is all of it, so it is
            // simply locked again.
            let _key = unlock(&section, "pw").expect("unlock");
            set_mark(&section, "opening").expect("mark");
            assert!(recover(&book).is_empty());
            assert_eq!(state(&section), Some(State::Locked));
            assert!(!page.exists());
            assert!(readable(&book).is_empty());
        }
    }

    /// The tree can be older than the folder, and a sync tool can bring an old mark back.
    #[test]
    fn recovery_never_deletes_pages_that_are_not_in_a_sealed_file() {
        let t = TempDir::new("protect-recover-stale");
        let (book, section, _) = notebook(&t, PageFormat::Html);
        let plain = tree::load_tree(&section).expect("tree").children;
        assert!(!plain.is_empty(), "the section has pages");
        protect(&section, "pw").expect("protect");
        let old = [tree::load_tree(&book).expect("tree")];
        unprotect(&section, "pw").expect("take the password away");
        set_mark(&section, "sealed").expect("an old mark arrives");
        assert_eq!(recover_in(&old), Recovered::default(), "it has no password any more");
        assert!(plain.iter().all(|page| page.path.is_dir()), "its pages are kept");

        set_protected(&section, true).expect("protected again, with its sealed file not here yet");
        assert_eq!(
            recover_in(&old),
            Recovered { open: vec![section.clone()], changed: vec![section.clone()] },
            "part way through locking with no sealed file: left open and reported in both lists"
        );
        assert!(plain.iter().all(|page| page.path.is_dir()), "its pages are kept");
    }

    #[test]
    fn recovery_from_the_tree_in_memory_says_what_it_changed() {
        let t = TempDir::new("protect-recover-in");
        let (book, section, _) = notebook(&t, PageFormat::Html);
        let settings = Settings::at(t.path().join("settings.toml"));
        let left_open = ops::create_node(&book, "Left open", NodeKind::Section, None, &settings).expect("section");
        for section in [&section, &left_open] {
            protect(section, "pw").expect("protect");
        }
        let load = || [tree::load_tree(&book).expect("tree")];
        assert_eq!(recover_in(&load()), Recovered::default(), "both locked: nothing to do");
        drop(unlock(&section, "pw").expect("unlock"));
        drop(unlock(&left_open, "pw").expect("unlock"));
        set_mark(&section, "sealed").expect("stopped part way through locking");
        assert_eq!(recover_in(&load()), Recovered { open: vec![left_open.clone()], changed: vec![section.clone()] });
        assert_eq!(state(&section), Some(State::Locked));
        assert_eq!(recover_in(&load()), Recovered { open: vec![left_open], changed: vec![] }, "nothing more to tidy");
    }

    #[test]
    fn tidy_keeps_the_plain_files_when_the_sealed_file_is_not_whole() {
        let t = TempDir::new("protect-tidy-guard");
        let (_, section, page) = notebook(&t, PageFormat::Html);
        for sealed in [None, Some(&b""[..]), Some(&b"not a sealed file"[..])] {
            match sealed {
                Some(bytes) => fs::write(section.join(SEALED), bytes).expect("sealed fixture"),
                None => {
                    let _ = fs::remove_file(section.join(SEALED));
                }
            }
            assert!(tidy(&section).is_err(), "{sealed:?}");
            assert!(page::load_page(&page).expect("plain page kept").body.contains(SECRET));
        }
    }

    #[test]
    fn recovery_keeps_the_plain_files_when_the_sealed_file_did_not_survive() {
        let t = TempDir::new("protect-recover-damaged");
        let (book, section, page) = notebook(&t, PageFormat::Html);
        protect(&section, "pw").expect("protect");
        assert!(fs::metadata(section.join(SEALED)).expect("sealed file").len() > 0);
        let names: Vec<String> = fs::read_dir(&section).expect("dir").flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert!(names.iter().all(|n| !n.contains("tmp-write") && !page::is_write_staging_name(n)), "{names:?}");
        let _key = unlock(&section, "pw").expect("unlock");

        // A power cut left the sealed mark on disk but the sealed file empty. The
        // plain files are the only copy, so recovery leaves the section open.
        fs::write(section.join(SEALED), b"").expect("empty sealed file");
        set_mark(&section, "sealed").expect("mark");
        assert_eq!(recover(&book), std::slice::from_ref(&section));
        assert_eq!(state(&section), Some(State::Unlocked));
        assert!(page::load_page(&page).expect("plain page kept").body.contains(SECRET));

        // The same when the sealed file is missing altogether.
        fs::remove_file(section.join(SEALED)).expect("remove sealed file");
        set_mark(&section, "opening").expect("mark");
        assert_eq!(recover(&book), std::slice::from_ref(&section));
        assert_eq!(state(&section), Some(State::Unlocked));
        assert!(page::load_page(&page).expect("plain page kept").body.contains(SECRET));
    }

    #[test]
    fn the_password_can_be_changed_and_taken_away() {
        for format in PageFormat::ALL {
            let t = TempDir::new("protect-change");
            let (book, section, page) = notebook(&t, format);
            protect(&section, "first").expect("protect");
            assert!(change_password(&section, "wrong", "second").is_err_and(|e| is_wrong_password(&e)));
            assert!(change_password(&section, "first", "second").expect("change").is_none());
            assert!(unlock(&section, "first").is_err_and(|e| is_wrong_password(&e)));
            let key = unlock(&section, "second").expect("unlock");
            let key = change_password(&section, "second", "third").expect("change").unwrap_or(key);
            lock(&section, &key).expect("lock");
            unprotect(&section, "third").expect("unprotect");
            assert_eq!(state(&section), None);
            assert!(!section.join(SEALED).exists());
            assert!(page::load_page(&page).expect("page").body.contains(SECRET));
            assert!(!fs::read_to_string(section.join("_node.toml")).expect("node").contains("protected"));
            assert!(!readable(&book).is_empty());
        }
    }

    #[test]
    fn backups_and_the_recycle_bin_never_hold_a_plain_copy() {
        for format in PageFormat::ALL {
            let t = TempDir::new("protect-copies");
            let (book, section, page) = notebook(&t, format);
            protect(&section, "pw").expect("protect");
            let key = unlock(&section, "pw").expect("unlock");
            let backups = t.path().join("backups");
            crate::backup::back_up(&book, &backups).expect("backup while unlocked");
            assert!(readable(&backups).is_empty(), "{format:?}: {:?}", readable(&backups));

            // A page deleted while the section is open is gone, not kept readable in the bin.
            let inner = tree::child_dirs(&page).into_iter().next().expect("subpage");
            assert_eq!(crate::recycle::delete(&book, &inner).expect("delete"), 1);
            assert!(!inner.exists());
            assert!(crate::recycle::delete(&book, &section).is_err(), "an open section is locked before it is deleted");
            lock(&section, &key).expect("lock");
            crate::recycle::delete(&book, &section).expect("delete the locked section");
            assert!(readable(&book).is_empty());
            assert_eq!(crate::recycle::list(&book).expect("bin").len(), 1);
        }
    }

    #[test]
    fn a_damaged_archive_is_refused_before_anything_is_written() {
        let t = TempDir::new("protect-unpack");
        let mut archive = b"NCPACK1\0".to_vec();
        let name = "../escape.txt";
        archive.push(b'f');
        archive.extend_from_slice(&(name.len() as u32).to_le_bytes());
        archive.extend_from_slice(name.as_bytes());
        archive.extend_from_slice(&3u64.to_le_bytes());
        archive.extend_from_slice(b"bad");
        assert!(unpack(t.path(), &archive).is_err());
        assert!(!t.path().parent().expect("parent").join("escape.txt").exists());
        assert!(unpack(t.path(), b"NCPACK1\0f\xff\xff").is_err());
    }
}
