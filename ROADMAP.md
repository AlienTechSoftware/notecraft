# Roadmap

Last reviewed: 2026-12-11. Status of the alpha, measured where a number is given.

## State today

- Version 0.0.33, released nightly for Windows, macOS, Linux (x86_64 and ARM64), FreeBSD and
  Android, with the browser demo at [notecraft.cloud](https://notecraft.cloud/).
- About 2,950 tests across the workspace. CI normally builds and tests on Linux, Windows and macOS.
  Documentation-only pull requests skip that matrix. Packaging and website deployment have separate workflows.
- Line coverage was last measured on 2026-10-17 (87.8% of lines), before most of today's code; it
  has not been measured again.

## Done

- Folder format for notebooks, section groups, sections and pages, any depth. A new notebook
  starts with one section and one page, as people expect, and a new page carries its date.
- Two page formats (HTML default, CMGFM) with a settings cascade.
- Command registry shared by the window, the command line, the control channel and the MCP
  server.
- Native egui app: tree with coloured notebook and section icons in the familiar style, page with
  formatted writing (Markdown), equations, attachments, search, autosave, full page view.
- **The page editor**: a real caret on the formatted page, for HTML pages as well as Markdown
  ones, written back to the page's own format, with a round-trip gate that makes a page
  read-only rather than lose its markup.
- **The ribbon**: Home, Insert and View tabs with Office-style groups, the Styles and Tags
  galleries, a contextual Source tab, and the File screen. Controls that are not built say so.
- Tags: to-do boxes and the other familiar marks, stored as plain text.
- Colours per notebook, section group and section, stored in `_node.toml`.
- 12 themes with contrast checks and a sun or moon switcher.
- Control channel, headless screenshot runner, paired-comparison UI tests.
- **MCP server** (`notecraft-cli mcp`), headless or against a running window. See
  [`docs/mcp.md`](docs/mcp.md).
- The `.one` reader: the container (header, file node lists, object spaces, objects,
  property sets, inserted files) and the object model ([MS-ONE]: sections, pages, outlines,
  text runs, pictures, attachments), read only, with synthetic-file tests.
- Containers: a page is a sheet of boxes, each with its place, width and blocks, moved by
  the bar on top and resized by the right edge, kept in the page's own file.
- Arabic and right-to-left: Noto Naskh Arabic bundled, so the scripts draw at all; a
  direction for the page, for a paragraph and for a run, each written into the text itself as
  the Unicode mark or isolate, so it travels with the file; right-to-left lines drawn from the
  right edge, bullets, boxes and tag marks included; a line that mixes the two directions laid
  out by the Unicode algorithm (`crates/text`, over parley), with a caret of NoteCraft's own
  in it, because egui cannot place one in a shaped script.
- **Drawing**: pens, fountain pens, pencils, brush pens and highlighters with pressure, erasers,
  Select and Lasso Select, ten shapes, a ruler, Automatic Shapes, Ink Replay, Ink to Text and Ink
  to Math, drawing anywhere on the open page.
- **The rest of the ribbon**: Draw, History and Review tabs, a Table tab, fonts, sizes, colours,
  highlights and alignment, Customize the Ribbon, the Simplified Ribbon, and folding with Ctrl+F1
  or a double-click on a tab.
- **Import in the window and from the command line**: ink, tags, `.onetoc2` order and colours,
  `.onepkg` packages and OneDrive-packaged sections.
- **Pasting** formatted HTML and, in a separate paste path, pictures from other apps through `arboard`.
- Mermaid diagrams drawn in the page; clickable links; page templates; printouts; printing.
- Note windows and Quick Notes; spelling and the thesaurus; password-protected sections; page
  versions, recent edits, authors and a recycle bin; backups; audio and video recording, local
  dictation and live captions.
- The interface in 22 languages and the Welcome notebook in 16.
- The Android app and the phone-width layout (issue #12).
- Gates: `cargo xtask ci`.

## Next (in this order)

What is left of the earlier list, in its order; the open issues hold the detail.

- **Performance markers**: repeatable markers and measurements for startup, page loading,
  editing, saving, search, memory, and rendering.
- **Android**: device checks, the soft keyboard and pens on phones (#727, #672, #845), and
  Android's own file pickers (`docs/gaps.md`).
1. **Import, the rest**: page dates and password protected sections, and tags in a section that
   also has pictures, files or ink.
2. **Pasting, the rest**: RTF, NoteCraft's own page format, and copying a selection as a picture.
3. **The ribbon, the rest**: a Help tab, and one layout for every group (#372).
4. **Containers, the rest of them**: dragging blocks between boxes, a box that measures its own
   height, and a picture in a box of its own.
5. **Mermaid, the rest**: zoom and pan, and saving the drawn picture beside the page.
6. **Bold and italic font faces**, which need a bundled family and a licence check.
7. **Right-to-left, the rest of it**: honouring the run isolates when drawing and a mirrored
   window for an interface in Arabic. Then the advanced options Word has, such as which digits to
   show.
8. Re-measure coverage.

## Open decisions for the owner

None open here; questions for the owner are asked in the issues.

Settled: `.one` support is import only for now, and the code is licensed MIT OR Apache-2.0,
the same as the sibling Craft apps (owner, 2026-10-17).

See [`docs/gaps.md`](docs/gaps.md) for the full list of gaps and
[`docs/feature-parity.md`](docs/feature-parity.md) for feature parity.
