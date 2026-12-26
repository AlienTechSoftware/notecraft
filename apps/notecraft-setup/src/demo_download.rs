use crate::install_edition_named;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// The release identity the desktop expects. It is resolved from the exact release tag for the
/// running core version, never from "latest".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseIdentity {
    /// Core and assets version, for example `0.0.41`.
    pub version: String,
    /// Full immutable `notecraft-assets` commit the release was built from.
    pub source_commit: String,
    /// Page format to install: `html` or `cmgfm`.
    pub format: String,
}

/// One downloadable artifact as the release manifest describes it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ArtifactRecord {
    pub file: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Debug, Deserialize)]
struct ReleaseManifest {
    schema: u32,
    version: String,
    compatibility: Compatibility,
    source_commit: String,
    artifacts: BTreeMap<String, ArtifactRecord>,
}

#[derive(Debug, Deserialize)]
struct Compatibility {
    core: String,
}

/// Reads the published release manifest and returns the artifact record for the requested format.
/// Fails when the manifest describes another version or commit, or does not publish the format.
pub fn parse_release_manifest(bytes: &[u8], expected: &ReleaseIdentity) -> io::Result<ArtifactRecord> {
    let manifest: ReleaseManifest = serde_json::from_slice(bytes).map_err(invalid_data)?;
    if manifest.schema != 1
        || manifest.version != expected.version
        || manifest.compatibility.core != expected.version
        || manifest.source_commit != expected.source_commit
    {
        return Err(invalid_data("demo release manifest identity does not match the requested snapshot"));
    }
    let record = manifest
        .artifacts
        .get(&expected.format)
        .cloned()
        .ok_or_else(|| invalid_data(format!("demo release manifest publishes no {} artifact", expected.format)))?;
    if record.file != format!("notecraft-demo-{}-v{}.zip", expected.format, expected.version) {
        return Err(invalid_data("demo release manifest names an unexpected artifact file"));
    }
    if record.sha256.len() != 64 || !record.sha256.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')) {
        return Err(invalid_data("demo release manifest has a malformed SHA-256"));
    }
    Ok(record)
}

/// The folder the full demo installs into. It is distinct from the small Welcome notebook
/// (`welcome-to-notecraft`), which a download never replaces.
pub const DEMO_NOTEBOOK_NAME: &str = "demo-notebook";

/// Checks a downloaded archive before anything is extracted: exact size, SHA-256, and safe,
/// unique entry paths. Structure of the notebook itself is checked by the installer.
pub fn verify_artifact(path: &Path, record: &ArtifactRecord) -> io::Result<()> {
    let metadata = std::fs::metadata(path)?;
    if metadata.len() != record.size {
        return Err(invalid_data("demo artifact size does not match its manifest"));
    }
    let mut file = File::open(path)?;
    let mut digest = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    if format!("{:x}", digest.finalize()) != record.sha256.to_ascii_lowercase() {
        return Err(invalid_data("demo artifact checksum does not match its manifest"));
    }
    let mut archive = zip::ZipArchive::new(File::open(path)?).map_err(invalid_data)?;
    if archive.is_empty() {
        return Err(invalid_data("demo artifact is empty"));
    }
    let mut seen = HashSet::new();
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(invalid_data)?;
        let relative = entry.enclosed_name().ok_or_else(|| invalid_data("demo artifact contains an unsafe path"))?;
        if !seen.insert(relative) {
            return Err(invalid_data("demo artifact contains a duplicate path"));
        }
    }
    Ok(())
}

/// Verifies an archive, extracts it into a temporary staging folder under the requested format,
/// and installs it through the existing validated installer. Nothing is written to the notebooks
/// folder unless the whole edition validates.
pub fn install_verified_archive(path: &Path, record: &ArtifactRecord, notebooks_root: &Path, format: &str) -> io::Result<PathBuf> {
    if !matches!(format, "html" | "cmgfm") {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("unknown page format {format:?}")));
    }
    refuse_existing_demo(notebooks_root)?;
    verify_artifact(path, record)?;
    let staging = tempfile::tempdir()?;
    let format_root = staging.path().join(format);
    std::fs::create_dir_all(&format_root)?;
    let mut archive = zip::ZipArchive::new(File::open(path)?).map_err(invalid_data)?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(invalid_data)?;
        let relative = entry.enclosed_name().ok_or_else(|| invalid_data("demo artifact contains an unsafe path"))?;
        let target = format_root.join(relative);
        if entry.is_dir() {
            std::fs::create_dir_all(&target)?;
        } else {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            io::copy(&mut entry, &mut File::create(&target)?)?;
        }
    }
    install_edition_named(staging.path(), notebooks_root, format, DEMO_NOTEBOOK_NAME)
}

/// A download never replaces an installed demo notebook, because the person may have edited it.
/// The folder must be moved or renamed first.
pub fn refuse_existing_demo(notebooks_root: &Path) -> io::Result<()> {
    if notebooks_root.join(DEMO_NOTEBOOK_NAME).exists() {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "the demo notebook is already installed; move or rename it to download again"));
    }
    Ok(())
}

fn invalid_data(error: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::TempDir;

    const COMMIT: &str = "ebb0ce2b2a3f0d11218549c5e969ab48f9bc0d9c";
    const HTML_SHA: &str = "c0a82460f1870021baab6e55d939314ccff04debe44ed01c6d0e34762360079b";

    /// The release manifest as published for v0.0.41 (trimmed to the fields the desktop reads).
    const PUBLISHED_MANIFEST: &str = r#"{
  "schema": 1,
  "name": "notecraft-assets",
  "version": "0.0.41",
  "compatibility": { "core": "0.0.41" },
  "source_commit": "ebb0ce2b2a3f0d11218549c5e969ab48f9bc0d9c",
  "artifacts": {
    "html": { "file": "notecraft-demo-html-v0.0.41.zip", "sha256": "c0a82460f1870021baab6e55d939314ccff04debe44ed01c6d0e34762360079b", "size": 40452506 },
    "cmgfm": { "file": "notecraft-demo-cmgfm-v0.0.41.zip", "sha256": "3f85d7eb777aa26d5a47a79ceb1be5c0b87fed7b908342f2cc826af854bfe029", "size": 40388284 },
    "all": { "file": "notecraft-demo-all-v0.0.41.zip", "sha256": "9b52d7db58f76e6b7b617972736031bfc8b8db02251975cf227fff268c496653", "size": 80863472 }
  },
  "languages": ["00-start", "10-en", "11-es", "12-fr", "13-de", "14-hi", "15-ru", "16-zh", "17-ja", "18-ko", "19-tr", "20-ar", "21-fa", "22-ur", "23-he", "24-pl", "25-pt", "26-uk", "27-hu"],
  "parity": "passed",
  "file_counts": { "html": 1032, "cmgfm": 1032 }
}"#;

    const LANGUAGES: [&str; 18] = [
        "10-en", "11-es", "12-fr", "13-de", "14-hi", "15-ru", "16-zh", "17-ja", "18-ko", "19-tr", "20-ar", "21-fa", "22-ur", "23-he", "24-pl",
        "25-pt", "26-uk", "27-hu",
    ];

    fn identity() -> ReleaseIdentity {
        ReleaseIdentity { version: "0.0.41".into(), source_commit: COMMIT.into(), format: "html".into() }
    }

    /// A format-specific archive rooted directly at the notebook, like the published ZIP.
    fn published_layout_entries() -> Vec<(String, Vec<u8>)> {
        let mut entries = vec![
            ("_node.toml".to_string(), b"root".to_vec()),
            ("00-start/_node.toml".to_string(), b"start".to_vec()),
            ("00-start/welcome/index.html".to_string(), b"<html>welcome</html>".to_vec()),
        ];
        for language in LANGUAGES {
            entries.push((format!("{language}/_node.toml"), language.as_bytes().to_vec()));
        }
        entries
    }

    /// Writes a ZIP from the given entries and returns its path with a record that matches it.
    fn write_archive(dir: &Path, entries: &[(String, Vec<u8>)]) -> (PathBuf, ArtifactRecord) {
        let path = dir.join("notecraft-demo-html-v0.0.41.zip");
        let file = File::create(&path).expect("archive fixture");
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        for (name, bytes) in entries {
            zip.start_file(name.as_str(), options).expect("archive entry");
            zip.write_all(bytes).expect("archive bytes");
        }
        zip.finish().expect("finish archive");
        let bytes = std::fs::read(&path).expect("read archive fixture");
        let mut digest = Sha256::new();
        digest.update(&bytes);
        let record =
            ArtifactRecord { file: "notecraft-demo-html-v0.0.41.zip".into(), sha256: format!("{:x}", digest.finalize()), size: bytes.len() as u64 };
        (path, record)
    }

    #[test]
    fn parses_the_published_manifest_for_the_requested_format() {
        let record = parse_release_manifest(PUBLISHED_MANIFEST.as_bytes(), &identity()).expect("published manifest");
        assert_eq!(record.file, "notecraft-demo-html-v0.0.41.zip");
        assert_eq!(record.sha256, HTML_SHA);
        assert_eq!(record.size, 40_452_506);
    }

    #[test]
    fn rejects_a_manifest_for_another_core_version() {
        let expected = ReleaseIdentity { version: "0.0.42".into(), ..identity() };
        let error = parse_release_manifest(PUBLISHED_MANIFEST.as_bytes(), &expected).expect_err("other version");
        assert!(error.to_string().contains("identity"), "{error}");
    }

    #[test]
    fn rejects_a_manifest_for_another_source_commit() {
        let expected = ReleaseIdentity { source_commit: "0".repeat(40), ..identity() };
        let error = parse_release_manifest(PUBLISHED_MANIFEST.as_bytes(), &expected).expect_err("other commit");
        assert!(error.to_string().contains("identity"), "{error}");
    }

    #[test]
    fn rejects_a_format_the_manifest_does_not_publish() {
        let expected = ReleaseIdentity { format: "docx".into(), ..identity() };
        let error = parse_release_manifest(PUBLISHED_MANIFEST.as_bytes(), &expected).expect_err("unknown format");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn accepts_a_format_specific_archive_rooted_at_the_notebook() {
        let temp = TempDir::new().expect("temp");
        let (path, record) = write_archive(temp.path(), &published_layout_entries());
        verify_artifact(&path, &record).expect("published layout verifies");
    }

    #[test]
    fn rejects_a_checksum_mismatch_before_extraction() {
        let temp = TempDir::new().expect("temp");
        let (path, mut record) = write_archive(temp.path(), &published_layout_entries());
        record.sha256 = "0".repeat(64);
        let error = verify_artifact(&path, &record).expect_err("bad checksum");
        assert!(error.to_string().contains("checksum"), "{error}");
    }

    #[test]
    fn rejects_a_size_mismatch_before_extraction() {
        let temp = TempDir::new().expect("temp");
        let (path, mut record) = write_archive(temp.path(), &published_layout_entries());
        record.size += 1;
        let error = verify_artifact(&path, &record).expect_err("bad size");
        assert!(error.to_string().contains("size"), "{error}");
    }

    #[test]
    fn rejects_an_entry_that_escapes_the_staging_folder() {
        let temp = TempDir::new().expect("temp");
        let mut entries = published_layout_entries();
        entries.push(("../escape.txt".to_string(), b"escaped".to_vec()));
        let (path, record) = write_archive(temp.path(), &entries);
        let error = verify_artifact(&path, &record).expect_err("unsafe path");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error.to_string().contains("unsafe"), "{error}");
    }

    #[test]
    fn installs_the_published_layout_as_the_selected_edition() {
        let temp = TempDir::new().expect("temp");
        let (path, record) = write_archive(temp.path(), &published_layout_entries());
        let notebooks = temp.path().join("notebooks");
        std::fs::create_dir_all(&notebooks).expect("notebooks root");
        let installed = install_verified_archive(&path, &record, &notebooks, "html").expect("install");
        assert!(installed.join("00-start/welcome/index.html").is_file());
        assert!(installed.join("10-en/_node.toml").is_file());
    }

    #[test]
    fn installs_the_full_demo_as_demo_notebook_beside_the_welcome_notebook() {
        let temp = TempDir::new().expect("temp");
        let (path, record) = write_archive(temp.path(), &published_layout_entries());
        let notebooks = temp.path().join("notebooks");
        let welcome = notebooks.join("welcome-to-notecraft");
        std::fs::create_dir_all(&welcome).expect("existing welcome notebook");
        std::fs::write(welcome.join("keep.txt"), "welcome").expect("welcome file");
        let installed = install_verified_archive(&path, &record, &notebooks, "html").expect("install");
        assert_eq!(installed, notebooks.join(DEMO_NOTEBOOK_NAME));
        assert!(installed.join("00-start/welcome/index.html").is_file());
        assert_eq!(std::fs::read_to_string(welcome.join("keep.txt")).expect("welcome kept"), "welcome");
    }

    #[test]
    fn an_existing_demo_notebook_is_never_replaced_by_a_download() {
        let temp = TempDir::new().expect("temp");
        let (path, record) = write_archive(temp.path(), &published_layout_entries());
        let notebooks = temp.path().join("notebooks");
        let demo = notebooks.join(DEMO_NOTEBOOK_NAME);
        std::fs::create_dir_all(&demo).expect("existing demo");
        std::fs::write(demo.join("my-edit.txt"), "mine").expect("edit");
        let error = install_verified_archive(&path, &record, &notebooks, "html").expect_err("must refuse");
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read_to_string(demo.join("my-edit.txt")).expect("edit kept"), "mine");
    }

    #[test]
    fn an_incomplete_archive_fails_without_creating_a_notebook() {
        let temp = TempDir::new().expect("temp");
        let entries: Vec<(String, Vec<u8>)> =
            published_layout_entries().into_iter().filter(|(name, _)| name != "00-start/welcome/index.html").collect();
        let (path, record) = write_archive(temp.path(), &entries);
        let notebooks = temp.path().join("notebooks");
        std::fs::create_dir_all(&notebooks).expect("notebooks root");
        let error = install_verified_archive(&path, &record, &notebooks, "html").expect_err("missing welcome page");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(std::fs::read_dir(&notebooks).expect("notebooks").count(), 0, "nothing may be written");
    }
}
