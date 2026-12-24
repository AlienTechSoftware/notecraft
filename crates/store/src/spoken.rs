//! Spoken words in recordings, for search (issue #550).
//!
//! NoteCraft hears nothing by itself: the words it can search are the ones a person approved
//! from a recording. Insert > Transcribe puts a link to the recording on the page and, under it,
//! each line of the approved transcript with its time in the recording:
//! `[00:01:05.200 - 00:01:09.800] the words`. Those lines are the index. A line belongs to the
//! last recording linked above it on the page.
//!
//! A recording or video beside a page with no timed line under any link to it cannot be
//! searched, and is reported as such, so the person knows which clips still need a transcript.

use notecraft_formats::{Block, render};
use std::path::{Path, PathBuf};

/// The setting that turns searching spoken words on. Off unless it is `true`, as OneNote's
/// Audio Search is off until it is turned on.
pub const SETTING: &str = "audio_search";

/// The kinds of file taken for a recording or a video.
pub const MEDIA_EXTENSIONS: &[&str] = &["wav", "mp3", "m4a", "aac", "ogg", "oga", "opus", "flac", "wma", "webm", "mp4", "m4v", "mov", "mkv", "avi"];

/// Whether a link or file name names a recording or a video.
pub fn is_media(name: &str) -> bool {
    let name = name.split(['#', '?']).next().unwrap_or(name);
    Path::new(name).extension().and_then(|e| e.to_str()).is_some_and(|e| MEDIA_EXTENSIONS.iter().any(|m| m.eq_ignore_ascii_case(e)))
}

/// One timed line of an approved transcript.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clip {
    /// The page the line is on.
    pub page: PathBuf,
    pub title: String,
    /// The recording, as the page links to it (`assets/Meeting.wav`).
    pub recording: String,
    pub start_ms: u64,
    pub end_ms: u64,
    /// The words, without their time.
    pub text: String,
    /// The line's block on the page, to put the caret on.
    pub block: usize,
}

/// A recording beside a page, or linked from it, with no timed transcript to search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unindexed {
    pub page: PathBuf,
    pub title: String,
    pub recording: String,
}

/// What a search of spoken words found, and the recordings it could not look in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub clips: Vec<Clip>,
    pub unindexed: Vec<Unindexed>,
}

/// `hh:mm:ss.mmm` in milliseconds.
fn millis(stamp: &str) -> Option<u64> {
    let (clock, ms) = stamp.trim().split_once('.')?;
    let mut parts = clock.split(':');
    let (h, m, s) = (parts.next()?.parse::<u64>().ok()?, parts.next()?.parse::<u64>().ok()?, parts.next()?.parse::<u64>().ok()?);
    if parts.next().is_some() || m > 59 || s > 59 || ms.len() != 3 {
        return None;
    }
    // Hours can be any number in a page written by hand.
    h.checked_mul(60)?.checked_add(m)?.checked_mul(60)?.checked_add(s)?.checked_mul(1000)?.checked_add(ms.parse().ok()?)
}

/// A transcript line's time and words: `[start - end] words`.
pub fn timed_line(text: &str) -> Option<(u64, u64, &str)> {
    let rest = text.trim_start().strip_prefix('[')?;
    let (range, words) = rest.split_once(']')?;
    let (start, end) = range.split_once(" - ")?;
    let (start, end) = (millis(start)?, millis(end)?);
    let words = words.trim();
    (end >= start && !words.is_empty()).then_some((start, end, words))
}

/// `hh:mm:ss`, for showing where in a recording a line is.
pub fn clock(ms: u64) -> String {
    let s = ms / 1000;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// The recording a block links to, if it links to one.
fn linked_recording(block: &Block) -> Option<String> {
    let Block::Paragraph(spans, _) = block else { return None };
    spans.iter().filter_map(|span| span.link.as_deref()).find(|link| is_media(link) && !link.contains("://")).map(str::to_string)
}

/// The timed transcript lines of one page, and its recordings that have none.
pub fn page_clips(dir: &Path) -> (Vec<Clip>, Vec<Unindexed>) {
    crate::search::with_pages(&[dir.to_owned()], true, true, |pages| {
        let Some(page) = pages.iter().find(|p| p.path == dir) else { return Default::default() };
        (page.clips.iter().map(|(clip, _)| clip.clone()).collect(), page.unindexed.clone())
    })
}

pub(crate) fn from_blocks(dir: &Path, title: &str, blocks: &[Block], assets: &[PathBuf]) -> (Vec<Clip>, Vec<Unindexed>) {
    let mut clips = Vec::new();
    let mut linked: Vec<String> = Vec::new();
    let mut current: Option<String> = None;
    for (index, block) in blocks.iter().enumerate() {
        if let Some(recording) = linked_recording(block) {
            if !linked.contains(&recording) {
                linked.push(recording.clone());
            }
            current = Some(recording);
            continue;
        }
        let Some(recording) = &current else { continue };
        let text = render::blocks_to_text(std::slice::from_ref(block));
        if let Some((start_ms, end_ms, words)) = timed_line(&text) {
            clips.push(Clip {
                page: dir.to_path_buf(),
                title: title.to_owned(),
                recording: recording.clone(),
                start_ms,
                end_ms,
                text: words.to_string(),
                block: index,
            });
        }
    }
    // Every recording the page links to or keeps beside it, once, by its link.
    let mut recordings = linked;
    // Generated attachment icons are PNG or SVG, never recordings.
    let mut files: Vec<String> = assets
        .iter()
        .filter_map(|path| {
            let name = path.file_name()?.to_string_lossy();
            (is_media(&name) && path.is_file()).then(|| format!("assets/{name}"))
        })
        .collect();
    files.sort();
    for file in files {
        if !recordings.contains(&file) {
            recordings.push(file);
        }
    }
    let unindexed = recordings
        .into_iter()
        .filter(|recording| !clips.iter().any(|clip| &clip.recording == recording))
        .map(|recording| Unindexed { page: dir.to_path_buf(), title: title.to_owned(), recording })
        .collect();
    (clips, unindexed)
}

/// The timed transcript lines under `roots` (pages, or folders of them) that hold every word of
/// `query`, in page order, at most `limit`, and every recording there with no timed transcript.
/// A word of the query matches a word of the line that starts with it, ignoring case.
pub fn search(roots: impl IntoIterator<Item = PathBuf>, query: &str, limit: usize) -> Found {
    let wanted = notecraft_search::tokenize(query);
    let roots: Vec<_> = roots.into_iter().collect();
    crate::search::with_pages(&roots, false, false, |pages| {
        let mut found = Found::default();
        for page in pages {
            found.unindexed.extend_from_slice(&page.unindexed);
            if wanted.is_empty() {
                continue;
            }
            for (clip, words) in &page.clips {
                if found.clips.len() >= limit {
                    break;
                }
                if wanted.iter().all(|want| words.iter().any(|word| word.starts_with(want.as_str()))) {
                    found.clips.push(clip.clone());
                }
            }
        }
        found
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;
    use crate::{NodeKind, PageFormat, Settings, ops, page};

    fn transcript_page(t: &TempDir, format: PageFormat) -> (PathBuf, PathBuf) {
        let settings = Settings::at(t.path().join("settings.toml"));
        let book = ops::create_notebook(t.path(), "Book", Some(format), &settings).expect("notebook");
        let section = ops::create_node(&book, "Meetings", NodeKind::Section, Some(format), &settings).expect("section");
        let page = ops::create_node(&section, "Standup", NodeKind::Page, Some(format), &settings).expect("page");
        std::fs::create_dir_all(page.join("assets")).expect("assets");
        std::fs::write(page.join("assets/Meeting.wav"), b"RIFF").expect("audio");
        std::fs::write(page.join("assets/Silent.mp4"), b"video").expect("video");
        let lines = [
            "Before the recording: budget talk elsewhere.",
            "[00:00:01.520 - 00:00:05.321] The budget for the quarter",
            "[00:01:05.000 - 00:01:09.800] Ship the folder format first",
            "Unstamped words",
        ];
        let body = match format {
            PageFormat::Html => {
                let mut b = format!("<p>{}</p><p><a href=\"assets/Meeting.wav\">Meeting.wav</a></p>", lines[0]);
                for line in &lines[1..] {
                    b.push_str(&format!("<p>{line}</p>"));
                }
                b
            }
            PageFormat::Cmgfm => {
                let mut b = format!("{}\n\n[Meeting.wav](assets/Meeting.wav)\n\n", lines[0]);
                for line in &lines[1..] {
                    b.push_str(&format!("{}\n\n", line.replace('[', "\\[").replace(']', "\\]")));
                }
                b
            }
        };
        page::save_body(&page, &body).expect("save");
        (book, page)
    }

    #[test]
    fn a_time_too_large_to_count_is_no_time() {
        assert_eq!(timed_line("[00:00:01.500 - 100:00:02.000] words"), Some((1_500, 360_002_000, "words")));
        assert_eq!(timed_line("[18446744073709551615:00:00.000 - 18446744073709551615:00:00.000] x"), None);
    }

    #[test]
    fn timed_lines_under_a_recording_are_found_with_their_time() {
        for format in PageFormat::ALL {
            let t = TempDir::new("spoken-search");
            let (book, page) = transcript_page(&t, format);
            let found = search([book.clone()], "BUDGET quart", 10);
            assert_eq!(found.clips.len(), 1, "{format:?}: only the timed line, not the words above the link: {found:?}");
            let clip = &found.clips[0];
            assert_eq!((clip.recording.as_str(), clip.start_ms, clip.end_ms), ("assets/Meeting.wav", 1520, 5321), "{format:?}");
            assert_eq!(clip.text, "The budget for the quarter");
            assert_eq!(clip.title, "Standup");
            let (clips, _) = page_clips(&page);
            assert_eq!(clips.iter().map(|c| c.block).collect::<Vec<_>>(), [clip.block, clip.block + 1], "{format:?}");
            assert_eq!(search([book.clone()], "folder", 10).clips[0].start_ms, 65_000);
            assert!(search([book.clone()], "unstamped", 10).clips.is_empty(), "a line with no time is not a clip");
            // The video has no transcript: it is reported, not searched.
            assert_eq!(found.unindexed.iter().map(|u| u.recording.as_str()).collect::<Vec<_>>(), ["assets/Silent.mp4"], "{format:?}");
        }
    }

    #[test]
    fn transcript_times_are_read_strictly() {
        assert_eq!(timed_line("[00:00:01.520 - 00:00:05.321] Words"), Some((1520, 5321, "Words")));
        assert_eq!(timed_line("[01:02:03.004 - 01:02:04.000]  x "), Some((3_723_004, 3_724_000, "x")));
        assert_eq!(timed_line("[00:00:05.000 - 00:00:01.000] backwards"), None);
        assert_eq!(timed_line("[00:61:00.000 - 00:62:00.000] bad minutes"), None);
        assert_eq!(timed_line("[00:00:01.520 - 00:00:05.321]"), None);
        assert_eq!(timed_line("No time here"), None);
        assert_eq!(clock(65_400), "00:01:05");
        assert!(is_media("assets/clip.MP4") && is_media("a.wav#t=5") && !is_media("photo.png"));
    }
}
