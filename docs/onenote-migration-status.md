# OneNote import migration: what is still open

Status as of 2026-12-04. Covers the move from the OfficeIMO bridge to the native reader, the ink
and attachment work (RFC 0003), and the Android checks. PR #702 was merged early by mistake (it
had auto-merge enabled); future PRs stay in draft until they are ready.

## Done

- **Native reader handles the real samples.** Compared with OfficeIMO on six real OneNote sections
  plus the synthetic attachment section: the same page titles and wording, and the native reader
  keeps the pictures and files that OfficeIMO drops.
- **OfficeIMO crashes on a real sample.** `Large Desktop.one` (from the onenote.rs samples) makes the
  bridge throw an exception. The native reader imports it.
- **Ink import is on `main`** (PR #574, Kaustubh). It writes each page's ink to `ink.svg` through
  the app's ink writer.
- **Original ink strokes are kept** beside each page's ink layer, in `ink-original.json` (PR #702,
  merged). Nothing renders from that file yet; it is kept for later use.
- **Ink data model** (`crates/formats/src/ink.rs`): stroke data with JSON and SVG forms, and an open
  metadata map. Round-trip tests pass.
- **Drawing block** (`Block::Drawing`): written and read the same way in HTML and CommonMark, with
  round-trip tests and a parity fixture entry (RFC 0003).
- **Synthetic attachment section** `attachment-formats.one`: PNG, JPEG, GIF, BMP, SVG, a picture
  with no recorded extension, and a text file. onenote.rs reads it, and the import keeps every byte
  in both formats (`crates/import/tests/attachment_formats.rs`).
- **Android APK builds** inside WSL Ubuntu 24.04, and `android/test.sh` passes on it.

## Not done

1. **Remove the OfficeIMO bridge.** Blocked on your confirmation. It is still in the code
   (`crates/import/src/officeimo.rs`, `notebook.rs`, the packaging, and the docs).
2. **OfficeIMO fails on our synthetic attachment section** ("committed transaction has an invalid
   sentinel checksum"). Probably a defect in the synthetic writer, not in real files. Needs checking
   before the comparison can cover attachments.
3. **Comparison on real notebooks with attachments.** The only real samples are the onenote.rs
   samples and OfficeIMO's own test files. No real notebook with pictures and files has been run
   through both readers yet.
4. **Synthetic fixtures still not accepted by onenote.rs:**
   - `asset-pack.one` has a deliberately missing picture, which onenote.rs rejects (`ResolutionFailed`).
   - The revision-history package keeps the old layout (no section metadata root), because the
     import test for it broke when the root was added. Root cause not found.
   - `broken.one` fails on purpose.
5. **onenote.rs image fix is not pushed.** The fix (take a picture's extension from its bytes) is
   committed locally on `fix/image-extension-from-bytes` in the onenote.rs checkout. Its `fork`
   remote points at `AlienTechSoftware/onenote.rs`, not a personal fork, so push it only after
   choosing the right remote.
6. **Ink import checks not done:**
   - stroke width units not checked against the app (the sample shows a width of 50);
   - pressure is not in OneNote's path data, so imported ink uses a neutral reading;
   - not checked in the running app.
7. **Ink editing in the app (RFC 0003, stage 3).** Imported ink can be edited only through the
   existing page layer, which has not been tested with imported drawings.
8. **Per-object drawing blocks are not wired into import.** The import writes the page layer only.
   Whether to add per-object blocks is still open (RFC 0003, section 10).
9. **Android on a device.** The smoke test has not run. The WSL `adb` wrapper passes no arguments
   through, so the script hangs or prints adb's help text. Options: run the smoke test from Windows
   with the Windows adb, or fix the wrapper.
10. **Android in CI.** CI runs clippy for arm64, and the packaging workflow builds the APK and runs
    `android/test.sh`. Nothing runs the app on an Android device in CI.
11. **CI matrix.** Linux, Windows and macOS run the full workspace tests on every change. Android is
    covered as described in item 10. No new matrix work is pending beyond that.
12. **Coverage.** The recorded baseline (`docs/coverage.json`) predates this work. On Linux the
    `import` crate is at 65.2% lines. The current branch has not been measured.
13. **Title truncation with a backslash** (`checkboxes_and_unicode.one`, native reader). Found during
    the comparison and set aside as low priority.

## Decisions needed from the owner

- Confirm removing OfficeIMO, once item 2 and item 3 are answered.
- Whether per-object drawing blocks are wanted in import (item 8).
- Which remote the onenote.rs fix goes to (item 5).
