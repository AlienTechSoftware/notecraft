use crate::install_edition;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactContract {
    pub version: String,
    pub source_commit: String,
    pub release_tag: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, serde::Deserialize)]
struct ArchiveManifest {
    compatibility: Compatibility,
    source_commit: String,
    release_tag: String,
}

#[derive(Debug, serde::Deserialize)]
struct Compatibility {
    core: String,
}

pub fn verify_artifact(path: &Path, contract: &ArtifactContract) -> io::Result<()> {
    let metadata = std::fs::metadata(path)?;
    if metadata.len() != contract.size {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "demo artifact size does not match its manifest"));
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
    let actual = format!("{:x}", digest.finalize());
    if actual != contract.sha256.to_ascii_lowercase() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "demo artifact checksum does not match its manifest"));
    }
    let archive = File::open(path)?;
    let mut zip = zip::ZipArchive::new(archive).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?;
    let mut has_manifest = false;
    let mut has_html = false;
    let mut has_cmgfm = false;
    for index in 0..zip.len() {
        let entry = zip.by_index(index).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?;
        let name = entry.name().map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?.replace('\\', "/");
        if name == "manifest.json" {
            has_manifest = true;
            let mut bytes = Vec::new();
            let mut entry = entry;
            entry.read_to_end(&mut bytes)?;
            let manifest: ArchiveManifest =
                serde_json::from_slice(&bytes).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?;
            if manifest.compatibility.core != contract.version
                || manifest.source_commit != contract.source_commit
                || manifest.release_tag != contract.release_tag
            {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "demo artifact manifest identity does not match the requested snapshot"));
            }
        }
        has_html |= name.starts_with("html/") || name == "html";
        has_cmgfm |= name.starts_with("cmgfm/") || name == "cmgfm";
    }
    if !has_manifest || !has_html || !has_cmgfm {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "demo artifact archive is missing its manifest or notebook editions"));
    }
    Ok(())
}

/// Verifies an archive, extracts only the selected edition into a temporary directory, and uses
/// the existing atomic notebook installer. The caller owns the final user-facing choice.
pub fn install_verified_archive(path: &Path, contract: &ArtifactContract, notebooks_root: &Path, format: &str) -> io::Result<PathBuf> {
    verify_artifact(path, contract)?;
    let temp = tempfile::tempdir()?;
    let file = File::open(path)?;
    let mut archive = zip::ZipArchive::new(file).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?;
    let format_root = temp.path().join(format);
    std::fs::create_dir_all(&format_root)?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?;
        let name = entry.name().map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?.replace('\\', "/");
        let Some(relative) = name.strip_prefix(&format!("{format}/")) else { continue };
        if relative.is_empty() || relative.contains("../") || relative.starts_with("../") || Path::new(relative).is_absolute() {
            continue;
        }
        let target = format_root.join(relative);
        if entry.is_dir() {
            std::fs::create_dir_all(&target)?;
        } else {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut output = File::create(target)?;
            std::io::copy(&mut entry, &mut output)?;
        }
    }
    install_edition(temp.path(), notebooks_root, format)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::TempDir;

    fn fixture() -> (TempDir, ArtifactContract) {
        let temp = TempDir::new().expect("temp fixture");
        let path = temp.path().join("demo.zip");
        let file = File::create(&path).expect("zip fixture");
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        for name in ["html/00-start/welcome/index.html", "cmgfm/00-start/welcome/index.md"] {
            zip.start_file(name, options).expect("zip entry");
            zip.write_all(b"fixture").expect("zip bytes");
        }
        // The manifest is deliberately written last; zip entry order is not part of the contract.
        zip.start_file("manifest.json", options).expect("manifest entry");
        zip.write_all(br#"{"compatibility":{"core":"0.0.41"},"source_commit":"source","release_tag":"v0.0.41"}"#).expect("manifest bytes");
        zip.finish().expect("finish zip");
        let bytes = std::fs::read(&path).expect("read fixture");
        let mut digest = Sha256::new();
        digest.update(&bytes);
        let contract = ArtifactContract {
            version: "0.0.41".into(),
            source_commit: "source".into(),
            release_tag: "v0.0.41".into(),
            size: bytes.len() as u64,
            sha256: format!("{:x}", digest.finalize()),
        };
        (temp, contract)
    }

    #[test]
    fn accepts_a_manifested_html_and_cmgfm_archive() {
        let (temp, contract) = fixture();
        verify_artifact(&temp.path().join("demo.zip"), &contract).expect("valid artifact");
    }

    #[test]
    fn rejects_a_checksum_mismatch_before_install() {
        let (temp, mut contract) = fixture();
        contract.sha256 = "0".repeat(64);
        let error = verify_artifact(&temp.path().join("demo.zip"), &contract).expect_err("bad checksum");
        assert!(error.to_string().contains("checksum"));
    }

    #[test]
    fn rejects_a_manifest_for_a_different_snapshot() {
        let (temp, mut contract) = fixture();
        contract.source_commit = "another-source".into();
        let error = verify_artifact(&temp.path().join("demo.zip"), &contract).expect_err("wrong source snapshot");
        assert!(error.to_string().contains("identity"));
    }

    #[test]
    fn rejects_an_archive_without_both_editions() {
        let (temp, contract) = fixture();
        let path = temp.path().join("demo.zip");
        let file = File::create(&path).expect("zip fixture");
        let mut zip = zip::ZipWriter::new(file);
        zip.start_file("manifest.json", zip::write::SimpleFileOptions::default()).expect("manifest");
        zip.write_all(b"fixture").expect("manifest bytes");
        zip.finish().expect("finish zip");
        let bytes = std::fs::read(&path).expect("read incomplete fixture");
        let mut digest = Sha256::new();
        digest.update(&bytes);
        let contract = ArtifactContract { size: bytes.len() as u64, sha256: format!("{:x}", digest.finalize()), ..contract };
        let error = verify_artifact(&path, &contract).expect_err("missing edition");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }
}
