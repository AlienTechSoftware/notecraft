# NoteCraft patch

This is `usvg` 0.45.1, the crate that reads an SVG picture and sets its text, which `egui_extras`
(through `resvg`) uses to draw SVG pictures and diagrams. The crate is offered under MIT or
Apache-2.0; NoteCraft takes it under Apache-2.0, whose text is in `LICENSE-APACHE`.

Two changes, both for diagram labels in Hindi and Hebrew drawing wrong:

- `src/text/layout.rs`: `form_glyph_clusters` gave a cluster of several glyphs the advance of its
  widest glyph instead of the sum of their advances. In Devanagari a letter and its vowel sign
  (र and ा in रा) are one cluster of two glyphs, so the next letter, or the space after the word,
  was drawn on top of the vowel sign, and words lost letters and ran together. The advance is now
  the sum, as in usvg from 0.48 on.
- `src/text/layout.rs` and `src/text/flatten.rs`: usvg reads no font variations, so a variable
  face is shaped and drawn at its default instance. Noto Sans Hebrew's default is Thin, so Hebrew
  came out faint. `regular_weight` picks Regular (`wght` 400) for a face whose default is something
  else and whose axis reaches 400, both when the text is shaped and when the glyph is outlined, as
  the window does for the same face (`crates/ui-egui/src/fonts.rs`). Every other face is drawn as
  before.

The tests are in `crates/ui-egui/src/diagramview.rs`. Drop the first change with the first
`egui_extras` release that uses usvg 0.48 or later; the second stays until usvg reads `wght`.

Nothing else in the crate changed, apart from dropping `Cargo.toml.orig`, `LICENSE-MIT` and the
registry's marker files, and adding the same `rustfmt.toml` as the other vendored crates.
