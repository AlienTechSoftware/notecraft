//! `cargo xtask assets-fetch`: makes the shared assets (fonts, translations, icons, the demo
//! notebook, fixtures) available to the build at the commit pinned in `assets.lock`.
//!
//! The build compiles them in from `NOTECRAFT_ASSETS` (set for every cargo run by `.cargo/config.toml`,
//! which points at `.notecraft-assets/`). A developer can keep the checkout elsewhere by setting
//! `NOTECRAFT_ASSETS`; set `NOTECRAFT_ASSETS_NO_PIN` to use a different commit there.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const REPOSITORY: &str = "https://github.com/AlienTechSoftware/notecraft-assets.git";

/// The pinned commit: the first line of `assets.lock` that is not a comment.
fn pinned_commit(root: &Path) -> Result<String, String> {
    let lock = root.join("assets.lock");
    let text = fs::read_to_string(&lock).map_err(|e| format!("read {}: {e}", lock.display()))?;
    let sha = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .ok_or_else(|| format!("{} names no commit", lock.display()))?;
    if sha.len() != 40 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("{} must name a full 40-character commit, found '{sha}'", lock.display()));
    }
    Ok(sha.to_ascii_lowercase())
}

fn git(dir: Option<&Path>, args: &[&str]) -> Result<String, String> {
    let mut command = Command::new("git");
    if let Some(dir) = dir {
        command.arg("-C").arg(dir);
    }
    let output = command.args(args).output().map_err(|e| format!("run git {}: {e}", args.join(" ")))?;
    if !output.status.success() {
        return Err(format!("git {} failed: {}", args.join(" "), String::from_utf8_lossy(&output.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Where the assets are for this build: `NOTECRAFT_ASSETS` if it is set, else `.notecraft-assets/`.
fn assets_dir(root: &Path) -> PathBuf {
    std::env::var_os("NOTECRAFT_ASSETS").map(PathBuf::from).unwrap_or_else(|| root.join(".notecraft-assets"))
}

pub(crate) fn run(root: &Path) -> Result<(), String> {
    let sha = pinned_commit(root)?;
    let dir = assets_dir(root);
    if !dir.join(".git").exists() {
        if dir.join("shared").join("i18n").is_dir() {
            // A folder that is not a git checkout (copied or unpacked by hand): use it as it is.
            println!("assets: using {} (not a git checkout, so not pinned)", dir.display());
            return Ok(());
        }
        git(None, &["clone", "--quiet", REPOSITORY, &dir.to_string_lossy()])?;
    }
    if std::env::var_os("NOTECRAFT_ASSETS_NO_PIN").is_some() {
        // A developer who wants another commit of the assets: check it out, and it is used as it is.
        let head = git(Some(&dir), &["rev-parse", "HEAD"])?;
        println!("assets: {} at {head} (the pin is {sha}; NOTECRAFT_ASSETS_NO_PIN is set)", dir.display());
        return Ok(());
    }
    let head = git(Some(&dir), &["rev-parse", "HEAD"])?;
    if head != sha {
        git(Some(&dir), &["fetch", "--quiet", "origin"])?;
        git(Some(&dir), &["checkout", "--quiet", "--detach", &sha])?;
    }
    let head = git(Some(&dir), &["rev-parse", "HEAD"])?;
    if head != sha {
        return Err(format!("{} is at {head}, not the pin {sha}", dir.display()));
    }
    if !dir.join("shared").join("i18n").is_dir() {
        return Err(format!("{} has no shared/i18n folder at {sha}", dir.display()));
    }
    println!("assets: {} at the pin {sha}", dir.display());
    Ok(())
}
