//! First-use download of the full demo notebook.
//!
//! Runs only after the person chooses "Get the demo notebook now". It resolves the release for
//! this exact core version, fetches its published manifest, downloads the chosen format's archive
//! with a bounded, checksummed transfer, and installs it through the verified installer. Nothing
//! is shown as installed until the whole edition validates.

use craft_update::http::{Http, Stop, Transfer};
use notecraft_setup::demo_download::{ReleaseIdentity, install_verified_archive, parse_release_manifest, refuse_existing_demo};
use std::path::{Path, PathBuf};

/// The demo release this build downloads: the newest published `notecraft-assets` release, pinned
/// explicitly. The core can ship before a new assets release. Moving the pin is a one-line change
/// made after AG1 publishes, so the core never waits on the assets build.
pub const PINNED_DEMO_VERSION: &str = "0.0.41";

/// The full immutable `notecraft-assets` commit behind [`PINNED_DEMO_VERSION`].
pub const PINNED_ASSETS_COMMIT: &str = "ebb0ce2b2a3f0d11218549c5e969ab48f9bc0d9c";

/// The manifest is a small JSON file; anything larger is refused.
pub const MANIFEST_MAX_BYTES: usize = 64 * 1024;

/// Base URL of the immutable assets release for exactly `version`. The tag is never "latest".
pub fn release_base_url(version: &str) -> String {
    format!("https://github.com/AlienTechSoftware/notecraft-assets/releases/download/v{version}")
}

/// Fetches the release manifest for `version`. A missing release is reported as such, so the
/// wizard can offer a retry without installing a different version.
pub fn fetch_manifest(http: &Http, base: &str, version: &str) -> Result<Vec<u8>, String> {
    match http.get_bytes(&format!("{base}/notecraft-assets-v{version}.json"), MANIFEST_MAX_BYTES)? {
        Some(bytes) => Ok(bytes),
        None => Err(format!("NoteCraft has no demo release for version {version} yet.")),
    }
}

/// Downloads the archive named by the manifest, verifies it, and installs it. `scratch` holds the
/// partial download and is cleared first, so a retry starts from a clean file. The archive is
/// removed afterwards whether or not the install succeeded.
pub fn download_and_install(
    http: &Http,
    base: &str,
    identity: &ReleaseIdentity,
    manifest: &[u8],
    notebooks_root: &Path,
    scratch: &Path,
    stop: &Stop,
    progress: &mut dyn FnMut(Transfer),
) -> Result<PathBuf, String> {
    refuse_existing_demo(notebooks_root).map_err(|error| error.to_string())?;
    let record = parse_release_manifest(manifest, identity).map_err(|error| error.to_string())?;
    std::fs::create_dir_all(scratch).map_err(|error| format!("couldn't create {} ({error})", scratch.display()))?;
    let archive = scratch.join(&record.file);
    let _ = std::fs::remove_file(&archive);
    let url = format!("{base}/{}", record.file);
    http.download(&url, &archive, record.size, &record.sha256, stop, progress)?;
    let installed = install_verified_archive(&archive, &record, notebooks_root, &identity.format).map_err(|error| error.to_string());
    let _ = std::fs::remove_file(&archive);
    installed
}

/// Downloads and installs the pinned full demo in the chosen format. `stop` pauses or cancels the
/// transfer, and `progress` reports bytes as they arrive. This is what the wizard's download runs on
/// a background thread.
pub fn install_full_demo(notebooks_root: &Path, format: &str, stop: &Stop, progress: &mut dyn FnMut(Transfer)) -> Result<PathBuf, String> {
    let identity =
        ReleaseIdentity { version: PINNED_DEMO_VERSION.to_owned(), source_commit: PINNED_ASSETS_COMMIT.to_owned(), format: format.to_owned() };
    let base = release_base_url(PINNED_DEMO_VERSION);
    let http = Http::new(concat!("NoteCraft/", env!("CARGO_PKG_VERSION"))).map_err(|error| format!("couldn't start the download ({error})"))?;
    let manifest = fetch_manifest(&http, &base, PINNED_DEMO_VERSION)?;
    let scratch = std::env::temp_dir().join("notecraft-demo-download");
    download_and_install(&http, &base, &identity, &manifest, notebooks_root, &scratch, stop, progress)
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::fs::File;
    use std::io::Write;
    use tempfile::TempDir;

    const VERSION: &str = "0.0.41";
    const COMMIT: &str = "ebb0ce2b2a3f0d11218549c5e969ab48f9bc0d9c";

    fn identity() -> ReleaseIdentity {
        ReleaseIdentity { version: VERSION.into(), source_commit: COMMIT.into(), format: "html".into() }
    }

    /// A published-layout archive: rooted at the notebook, with the Welcome page and 18 language directories.
    fn write_archive(path: &Path) {
        let file = File::create(path).expect("archive");
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        let mut entries =
            vec![("_node.toml".to_string(), "root".to_string()), ("00-start/welcome/index.html".to_string(), "<html></html>".to_string())];
        for language in [
            "10-en", "11-es", "12-fr", "13-de", "14-hi", "15-ru", "16-zh", "17-ja", "18-ko", "19-tr", "20-ar", "21-fa", "22-ur", "23-he", "24-pl",
            "25-pt", "26-uk", "27-hu",
        ] {
            entries.push((format!("{language}/_node.toml"), language.to_string()));
        }
        for (name, body) in entries {
            zip.start_file(name, options).expect("entry");
            zip.write_all(body.as_bytes()).expect("bytes");
        }
        zip.finish().expect("finish");
    }

    /// Writes the release folder (archive + manifest) and returns its file:/// base and the manifest bytes.
    fn release(dir: &Path, sha_override: Option<&str>) -> (String, Vec<u8>) {
        let archive = dir.join("notecraft-demo-html-v0.0.41.zip");
        write_archive(&archive);
        let bytes = std::fs::read(&archive).expect("read archive");
        let sha = match sha_override {
            Some(value) => value.to_string(),
            None => format!("{:x}", Sha256::digest(&bytes)),
        };
        let manifest = format!(
            r#"{{"schema":1,"version":"{VERSION}","compatibility":{{"core":"{VERSION}"}},"source_commit":"{COMMIT}","artifacts":{{"html":{{"file":"notecraft-demo-html-v0.0.41.zip","sha256":"{sha}","size":{}}}}}}}"#,
            bytes.len()
        );
        let base = format!("file:///{}", dir.display().to_string().replace('\\', "/"));
        (base, manifest.into_bytes())
    }

    #[test]
    fn release_base_is_the_exact_version_tag() {
        assert_eq!(release_base_url("0.0.41"), "https://github.com/AlienTechSoftware/notecraft-assets/releases/download/v0.0.41");
    }

    #[test]
    fn downloads_verifies_and_installs_the_chosen_edition() {
        let temp = TempDir::new().expect("temp");
        let source = temp.path().join("release");
        std::fs::create_dir_all(&source).expect("release folder");
        let (base, manifest) = release(&source, None);
        let notebooks = temp.path().join("notebooks");
        std::fs::create_dir_all(&notebooks).expect("notebooks");
        let scratch = temp.path().join("scratch");
        let installed = download_and_install(
            &Http::new("test").expect("http"),
            &base,
            &identity(),
            &manifest,
            &notebooks,
            &scratch,
            &Stop::default(),
            &mut |_| {},
        )
        .expect("download and install");
        assert!(installed.join("00-start/welcome/index.html").is_file());
        assert!(!scratch.join("notecraft-demo-html-v0.0.41.zip").exists(), "the archive is removed after install");
    }

    #[test]
    fn a_checksum_mismatch_installs_nothing() {
        let temp = TempDir::new().expect("temp");
        let source = temp.path().join("release");
        std::fs::create_dir_all(&source).expect("release folder");
        let (base, manifest) = release(&source, Some(&"0".repeat(64)));
        let notebooks = temp.path().join("notebooks");
        std::fs::create_dir_all(&notebooks).expect("notebooks");
        let scratch = temp.path().join("scratch");
        let error = download_and_install(
            &Http::new("test").expect("http"),
            &base,
            &identity(),
            &manifest,
            &notebooks,
            &scratch,
            &Stop::default(),
            &mut |_| {},
        )
        .expect_err("bad checksum");
        assert!(error.contains("checksum") || error.contains("SHA") || error.contains("sha"), "{error}");
        assert_eq!(std::fs::read_dir(&notebooks).expect("notebooks").count(), 0, "nothing may be installed");
    }

    #[test]
    fn a_manifest_for_another_version_is_refused_before_any_download() {
        let temp = TempDir::new().expect("temp");
        let source = temp.path().join("release");
        std::fs::create_dir_all(&source).expect("release folder");
        let (base, manifest) = release(&source, None);
        let other = ReleaseIdentity { version: "0.0.42".into(), ..identity() };
        let notebooks = temp.path().join("notebooks");
        std::fs::create_dir_all(&notebooks).expect("notebooks");
        let scratch = temp.path().join("scratch");
        let error =
            download_and_install(&Http::new("test").expect("http"), &base, &other, &manifest, &notebooks, &scratch, &Stop::default(), &mut |_| {})
                .expect_err("other version");
        assert!(error.contains("identity"), "{error}");
        assert!(!scratch.join("notecraft-demo-html-v0.0.41.zip").exists(), "no download may start");
    }
}
