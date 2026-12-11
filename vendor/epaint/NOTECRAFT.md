# NoteCraft patch

This is `epaint` 0.37.0, the crate that lays out and draws egui's text. The crate is
offered under MIT or Apache-2.0; NoteCraft takes it under Apache-2.0, whose text is in
`LICENSE-APACHE`.

Two changes, both for issue #857 (the words of a Hebrew or Arabic label read backwards):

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

Nothing else in the crate changed, apart from dropping `Cargo.toml.orig` and adding the same
`rustfmt.toml` as the other vendored crates.

The crate is patched in through `[patch.crates-io]` in the root `Cargo.toml`. The tests are
in `crates/ui-egui/tests/arabic_layout.rs`. Drop this copy when an egui release orders
right-to-left text itself (its source says `TODO(emilk): heed bidi characters`); those tests
say whether it does.
