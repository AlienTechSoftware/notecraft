# Replacing the OfficeIMO bridge: what was done

Status as of 2026-12-04. **The bridge is not removed.** OfficeIMO is still the fallback in
`crates/import/src/notebook.rs`. This document records what is in place and what is left.

## Which readers do the work now

| Reader | Where | Used for | Status |
|---|---|---|---|
| NoteCraft native reader | `crates/onenote` | Pages, text, pictures, files, tables, ink | Default path for sections it can read |
| `onenote_parser` 2.1.0 (onenote.rs) | `crates/import/src/tagged.rs` (PR #693) | Sections with tags | Merged; falls back to the native reader for sections with pictures or files |
| OfficeIMO (.NET bridge) | `crates/import/src/officeimo.rs`, `notebook.rs` | Fallback when the native reader cannot read a section | Still in place; removal waits for the owner |

onenote.rs is a dependency only through the tag reader. The native reader is NoteCraft's own code;
the onenote.rs project was used as a reference for the format.

## Done

- **Native reader** reads pages, text, pictures, files, tables and ink. Ink was ported from onenote.rs
  (paths, bounds, offsets, scaling). Its stroke counts match onenote.rs on the two ink samples
  (2 objects / 14 strokes, and 2 / 2).
- **Pictures and files keep their bytes.** Verified on the synthetic `attachment-formats.one`
  (PNG, JPEG, GIF, BMP, SVG, a no-extension picture, a text file) in both HTML and CommonMark.
- **Picture type from the bytes.** A picture with no recorded extension gets its type from its first
  bytes (`crates/parser/src/onenote/image.rs` in the onenote.rs checkout, and the matching path in
  NoteCraft). The onenote.rs side is committed locally, not pushed.
- **Comparison with OfficeIMO** on six real sections and the synthetic attachment section. Same page
  titles and wording. The native reader keeps pictures and files; OfficeIMO saves none. OfficeIMO
  throws an exception on `Large Desktop.one`; the native reader imports it.
- **Ink import** (on `main`, PR #574) writes each page's ink to `ink.svg`. PR #702 (merged) adds the
  original strokes beside it, in `ink-original.json`.
- **Synthetic sections** now carry the records onenote.rs requires. Twelve of fourteen synthetic
  sections parse in onenote.rs with no errors; `broken.one` fails on purpose and `asset-pack.one`
  fails on its deliberately missing picture.
- **Android** APK builds inside WSL, and `android/test.sh` passes on it.

## Not done

1. **Remove the OfficeIMO bridge.** Waiting on the owner's confirmation. Code to remove:
   `crates/import/src/officeimo.rs`, the calls in `notebook.rs`, the packaging of the bridge, and its docs
   (`docs/officeimo-bridge.md`).
2. **OfficeIMO fails on the synthetic attachment section** ("committed transaction has an invalid
   sentinel checksum"). Likely a generator defect, not a real-file defect. Check before the comparison
   can include attachments.
3. **Comparison on real notebooks with attachments.** Only the onenote.rs samples and OfficeIMO's own
   test files have been run through both readers.
4. **Fixtures onenote.rs does not accept:** `asset-pack.one` (missing picture) and the revision-history
   package (kept on the old layout; root cause not found).
5. **onenote.rs image fix not pushed.** Committed on `fix/image-extension-from-bytes` in the onenote.rs
   checkout. Its `fork` remote is `AlienTechSoftware/onenote.rs`, so choose the remote first.
6. **Ink checks:** stroke width units against the app; a check in the running app; editing imported ink.
7. **Per-object drawing blocks** are not wired into import. Owner decision (RFC 0003, section 10).
8. **Android on a device.** The smoke test has not run; the WSL adb wrapper does not pass arguments through.

## Tests that cover this

- `crates/import/tests/attachment_formats.rs`: pictures and files, both formats, bytes kept.
- `crates/import/tests/ink_import.rs` and `ink_original.rs`: ink layer and original strokes, both formats.
- `crates/import/tests/synthetic_corpus.rs`: totals for the synthetic set.
- `crates/import/tests/section_shapes.rs`: page order, nesting and section groups.
- `crates/onenote` unit tests: ink decoding (signed integers, GUIDs).
