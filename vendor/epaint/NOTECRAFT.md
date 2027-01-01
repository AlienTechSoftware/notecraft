# NoteCraft patch

This is `epaint` 0.37.0, the crate that lays out and draws egui's text. The crate is
offered under MIT or Apache-2.0; NoteCraft takes it under Apache-2.0, whose text is in
`LICENSE-APACHE`.

Two changes for issue #857 (the words of a Hebrew or Arabic label read backwards), one for
issue #1092 (a word in another font sits higher or lower than the words around it), and one for
issue #1069 (letters of some fonts are drawn white whatever the text's colour):

- `src/text/text_layout.rs`: after the rows of a galley are broken, aligned and justified,
  `reorder_rtl_rows` puts the pieces of each row that has right-to-left letters in it in
  reading order. epaint shapes each run with harfrust, which orders a right-to-left word
  correctly, but it places the runs left to right, and the space between two Hebrew words
  comes from the Latin face, so each word was a run of its own and the words came out
  backwards. This is the last step of the Unicode bidirectional algorithm (UAX #9, L2), on
  whole words: a word keeps its glyphs as harfrust ordered them, and only the words, spaces,
  numbers and marks move. A paragraph reads right to left when its first letter does (P2). A
  row with no right-to-left letter in it is not touched, so Latin, Devanagari, CJK and every
  other left-to-right text is laid out exactly as before. A bracket or quote mark that ends
  up reading right to left is drawn mirrored (L4), by reading its bitmap from the other side
  and keeping it inside its advance.
- `src/text/text_layout_types.rs`: `Row::char_at` counts the glyphs left of the pointer by
  where they are, instead of taking the first glyph past it. On a row that runs left to right
  the answer is the same; on a reordered row it is still the visual position, which
  NoteCraft's page editor turns into a character (`pageedit::char_at_laid`).
- `src/text/text_layout.rs` (#1092): `galley_from_rows` puts every section at the bottom of its
  row by its own font's line box (`Align::BOTTOM`, the default), so two fonts with different
  descents stand on two different baselines: Bengali in SutonnyMJ next to English in Arial sits
  lower than the English. `SharedBaseline` takes the row's tallest bottom-aligned line box as
  the reference and places a section in any other font family where the reference font, at
  that section's size, would put its baseline. A section in the reference family is placed
  exactly as before, so a row in one family (with any mix of sizes, and the small drop egui
  gives a subscript) is laid out as upstream does it, and top or centre aligned sections are
  not touched. The reference font stays where upstream puts it, and the row grows if a line
  box would not fit, as a word processor makes a line taller rather than moving its words; the
  galley's intrinsic size grows with it, and a centre aligned section is still centred in the
  height the row had without the group. This is a stopgap: drop
  it when page text is laid out by parley (Option B in
  `SKILLS/nc-uiux-bidi/references/caret-options.md`), which puts every run on one baseline
  itself. The tests are in `crates/ui-egui/tests/mixed_font_baseline.rs`.
- `src/text/font_face.rs` (#1069): `has_color_glyph` no longer counts a one-colour bitmap (an
  `EBDT` strike, which some fonts carry for small sizes) as a colour glyph like an emoji. Such a
  letter was painted white and never took the text's colour. It is now drawn from its outline.
  This is the change of <https://github.com/emilk/egui/pull/9033>, so drop it with the first egui
  release that has it. The test is in `crates/ui-egui/tests/bitmap_font_color.rs`.

Nothing else in the crate changed, apart from dropping `Cargo.toml.orig` and adding the same
`rustfmt.toml` as the other vendored crates.

The crate is patched in through `[patch.crates-io]` in the root `Cargo.toml`. The tests for
the #857 changes are in `crates/ui-egui/tests/arabic_layout.rs`. Drop this copy when an egui
release orders right-to-left text itself (its source says `TODO(emilk): heed bidi
characters`) and page text no longer needs the #1092 change; those tests say whether it does.
