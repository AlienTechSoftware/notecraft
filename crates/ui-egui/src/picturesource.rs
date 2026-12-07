//! Insert > Pictures > From Online and From Camera (issue #307): the two places a picture can
//! come from besides a file.
//!
//! From Online fetches one picture from an `https` address the person typed, only when they
//! press Insert, and puts a copy beside the page like any other picture, so the page opens
//! offline afterwards. From Camera takes one still from the computer's camera with FFmpeg, the
//! same recorder Record Video uses (see [`crate::videorec`]).
//!
//! Both write a file to a folder of their own under the system's temporary folder; the window
//! copies it into the page and removes the folder.

use crate::cmdline::{Command, FILE};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The largest picture fetched: more than any photograph a page needs.
pub const MOST_BYTES: u64 = 40 * 1024 * 1024;

/// The address typed, tidied, when it is a web address a picture can be fetched from: `https`
/// (or `http`), a host with a dot in it and no user name, and no spaces.
pub fn address(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let (scheme, rest) = typed.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return None;
    }
    if typed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    // "https://user@host" can hide where an address goes.
    if host.is_empty() || host.contains('@') || !host.split(':').next().unwrap_or("").contains('.') {
        return None;
    }
    Some(typed.to_string())
}

/// The file extension for a picture's content type, or `None` when it is not a picture the
/// page draws.
pub fn extension(content_type: &str) -> Option<&'static str> {
    let kind = content_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    Some(match kind.as_str() {
        "image/png" => "png",
        "image/jpeg" | "image/jpg" | "image/pjpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/bmp" | "image/x-ms-bmp" => "bmp",
        "image/svg+xml" => "svg",
        "image/jxl" => "jxl",
        _ => return None,
    })
}

/// The name the picture is kept under: the last part of the address when it is a plain file
/// name, else "picture", with the extension its content type calls for.
pub fn file_name(address: &str, extension: &str) -> String {
    let path = address.split_once("://").map_or(address, |(_, rest)| rest);
    let path = path.split(['?', '#']).next().unwrap_or("");
    let last = path.split('/').skip(1).filter(|p| !p.is_empty()).last().unwrap_or("");
    let stem = last.rsplit_once('.').map_or(last, |(stem, _)| stem);
    let stem: String = stem.chars().filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' ')).take(60).collect::<String>().trim().to_string();
    let stem = if stem.is_empty() { "picture".to_string() } else { stem };
    format!("{stem}.{extension}")
}

/// A folder of its own for one picture, under the system's temporary folder.
fn scratch() -> Result<PathBuf, String> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("notecraft-picture-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// Fetches the picture at `address` into a folder of its own. Runs on a thread of its own.
pub fn fetch(address: &str) -> Result<PathBuf, String> {
    let config = ureq::Agent::config_builder()
        .user_agent(format!("NoteCraft/{}", crate::backstage::VERSION))
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .tls_config(ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let response = agent.get(address).call().map_err(|e| crate::i18n::format_message_id("ui.online_picture_failed", &[("why", &e.to_string())]))?;
    let content_type = response.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let Some(extension) = extension(&content_type) else {
        return Err(crate::tl_id!("ui.online_picture_not_a_picture").to_string());
    };
    let mut bytes = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(MOST_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| crate::i18n::format_message_id("ui.online_picture_failed", &[("why", &e.to_string())]))?;
    if bytes.len() as u64 > MOST_BYTES {
        return Err(crate::tl_id!("ui.online_picture_too_large").to_string());
    }
    let dir = scratch()?;
    let file = dir.join(file_name(address, extension));
    std::fs::write(&file, &bytes).map_err(|e| e.to_string())?;
    Ok(file)
}

/// FFmpeg's command that takes one still from this computer's first camera into `{file}`.
pub fn camera_command() -> Result<Command, String> {
    let ffmpeg = crate::cmdline::find("ffmpeg").ok_or_else(|| crate::tl_id!("ui.camera_picture_no_ffmpeg").to_string())?;
    let program = ffmpeg.to_string_lossy().into_owned();
    let still = ["-frames:v", "1", "-y", FILE];
    if cfg!(target_os = "windows") {
        let mut list = std::process::Command::new(&ffmpeg);
        list.args(["-hide_banner", "-list_devices", "true", "-f", "dshow", "-i", "dummy"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null());
        crate::videorec::hide_console(&mut list);
        let listing = list.output().map(|o| String::from_utf8_lossy(&o.stderr).into_owned()).unwrap_or_default();
        let (video, _) = crate::videorec::dshow_devices(&listing);
        let camera = video.first().ok_or_else(|| crate::tl_id!("ui.video_no_camera").to_string())?;
        let mut args: Vec<String> = ["-hide_banner", "-f", "dshow", "-i"].map(String::from).to_vec();
        args.push(format!("video={camera}"));
        args.extend(still.map(String::from));
        Ok(Command { program, args })
    } else if cfg!(target_os = "macos") {
        let mut args = vec!["-hide_banner", "-f", "avfoundation", "-framerate", "30", "-i", "0"];
        args.extend(still);
        Ok(Command::new(&program, &args))
    } else {
        if !Path::new("/dev/video0").exists() {
            return Err(crate::tl_id!("ui.video_no_camera").to_string());
        }
        let mut args = vec!["-hide_banner", "-f", "v4l2", "-i", "/dev/video0"];
        args.extend(still);
        Ok(Command::new(&program, &args))
    }
}

/// Takes one still from the camera into a folder of its own. Runs on a thread of its own.
pub fn snap() -> Result<PathBuf, String> {
    let command = camera_command()?;
    let dir = scratch()?;
    let file = dir.join("camera.jpg");
    let args: Vec<String> = command.args.iter().map(|a| a.replace(FILE, &file.to_string_lossy())).collect();
    let mut run = std::process::Command::new(&command.program);
    run.args(&args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped());
    crate::videorec::hide_console(&mut run);
    let output = run.output().map_err(|e| crate::i18n::format_message_id("ui.camera_picture_failed", &[("why", &e.to_string())]))?;
    if !output.status.success() || !file.is_file() {
        let _ = std::fs::remove_dir_all(&dir);
        let said = String::from_utf8_lossy(&output.stderr);
        let why = said.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_string();
        return Err(crate::i18n::format_message_id("ui.camera_picture_failed", &[("why", &why)]));
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_addresses_are_fetched() {
        assert_eq!(address("  https://example.com/a.png "), Some("https://example.com/a.png".into()));
        assert!(address("http://pictures.example.org/x").is_some());
        for bad in [
            "ftp://example.com/a.png",
            "file:///C:/a.png",
            "https://user@example.com/a.png",
            "https://localhost/a.png",
            "https://a b.com/x",
            "example.com/a.png",
            "",
        ] {
            assert_eq!(address(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_pictures_the_page_draws_are_kept() {
        assert_eq!(extension("image/png"), Some("png"));
        assert_eq!(extension("IMAGE/JPEG; charset=binary"), Some("jpg"));
        assert_eq!(extension("image/svg+xml"), Some("svg"));
        assert_eq!(extension("text/html; charset=utf-8"), None);
        assert_eq!(extension(""), None);
    }

    #[test]
    fn the_picture_keeps_its_name_from_the_address() {
        assert_eq!(file_name("https://example.com/photos/Sunset%20x.jpeg?size=large", "jpg"), "Sunset20x.jpg");
        assert_eq!(file_name("https://example.com/", "png"), "picture.png");
        assert_eq!(file_name("https://example.com/render?id=4", "webp"), "render.webp");
        assert_eq!(file_name("https://example.com/../..", "png"), "picture.png");
    }
}
