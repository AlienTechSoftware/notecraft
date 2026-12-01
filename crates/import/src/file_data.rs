//! Read inserted files from a section or its companion folder (MS-ONESTORE 2.5.27).

use std::borrow::Cow;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use notecraft_onenote::Store;
use notecraft_store::assets::MAX_ASSET_BYTES;

pub(crate) struct FileData<'a> {
    store: &'a Store,
    section: &'a [u8],
    onefiles: Option<PathBuf>,
}

impl<'a> FileData<'a> {
    pub(crate) fn new(store: &'a Store, section: &'a [u8], source: Option<&Path>) -> Self {
        Self { store, section, onefiles: source.and_then(onefiles_dir) }
    }

    pub(crate) fn read(&self, reference: &str) -> Option<Cow<'a, [u8]>> {
        if let Some(name) = reference.strip_prefix("<file>") {
            let dir = self.onefiles.as_deref()?;
            if !is_onebin_name(name) {
                return None;
            }
            let path = dir.join(name);
            let meta = fs::symlink_metadata(&path).ok()?;
            if !meta.is_file() || meta.len() > MAX_ASSET_BYTES {
                return None;
            }
            let mut bytes = Vec::new();
            fs::File::open(path).ok()?.take(MAX_ASSET_BYTES + 1).read_to_end(&mut bytes).ok()?;
            return (bytes.len() as u64 <= MAX_ASSET_BYTES).then_some(Cow::Owned(bytes));
        }
        self.store.file_bytes(self.section, reference).map(Cow::Borrowed)
    }
}

fn onefiles_dir(section: &Path) -> Option<PathBuf> {
    // A section called Example.one stores external data in the sibling Example_onefiles.
    let parent = section.parent()?.as_os_str();
    let parent = if parent.is_empty() { Path::new(".") } else { Path::new(parent) }.canonicalize().ok()?;
    let mut name = section.file_stem()?.to_os_string();
    name.push("_onefiles");
    let dir = parent.join(name);
    if !fs::symlink_metadata(&dir).ok()?.is_dir() {
        return None;
    }
    let resolved = dir.canonicalize().ok()?;
    (resolved.parent() == Some(parent.as_path())).then_some(resolved)
}

fn is_onebin_name(name: &str) -> bool {
    let Some((uuid, extension)) = name.split_once('.') else { return false };
    if !extension.eq_ignore_ascii_case("onebin") || uuid.len() != 36 {
        return false;
    }
    uuid.bytes().enumerate().all(|(i, byte)| match i {
        8 | 13 | 18 | 23 => byte == b'-',
        _ => byte.is_ascii_hexdigit(),
    })
}
