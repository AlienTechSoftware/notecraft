> **Moved.** This RFC now lives at `docs/rfc/dom-ser/0003-ink-drawing-block.md` in the repository.
> This file is kept only as a pointer and will be removed once every reference is updated.

# RFC 0003: Ink drawings as a model block that keeps the original stroke data

| Field | Value |
|---|---|
| RFC | 0003 |
| Title | Ink drawings as a model block that keeps the original stroke data |
| Status | Accepted by the owner (section 8). Implementation in progress. |
| Version of this RFC | `ink-rfc 0.1-draft` |
| Owner | The NoteCraft owner. Working skills: `nc-dom-ser`, `nc-uiux-drawing`. |
| Affects | `crates/formats` (`markdown.rs`, `render.rs`), `crates/model`, `crates/import` (OneNote ink), `crates/onenote` (ink reader), `SKILLS/nc-dom-ser/references/fidelity-matrix.md` (Ink Drawings rows), `docs/ink-and-pressure.md` |
| Related | RFC 0001, RFC 0002, `docs/ink-and-pressure.md`, `SKILLS/nc-uiux-drawing/references/ink-scaling-and-edge-treatment.md` |

---

## 1. Summary

Ink drawings are page objects. Today a OneNote page with ink loses its drawings on import: no
reader, importer, or serializer handles ink. This RFC adds one block kind, `Drawing`, whose model
holds the drawing's original stroke data and any metadata we choose to attach. Both page formats
link the same stored data, so a drawing reads back the same from HTML or CommonMark.

## 2. Motivation

- A OneNote `InkContainer` is stroke data: points, pressure, colour and width per stroke, a
  bounding box, an offset from its parent, and nested ink groups. There is no bitmap fallback in
  the samples checked (`desktop_missing_ink.one`, `scaled_ink.one`, 0 image objects).
- A rendered picture of a drawing is a view. It cannot be edited back into strokes, and it loses
  the pressure and tool the ink contract requires us to keep.
- The model must be able to hold metadata we have not thought of yet, without a format change for
  each new field.

## 3. Model

A new variant of `Block` (`crates/formats/src/markdown.rs`), next to `Image`:

```rust
Drawing {
    /// Short text for the picture and for readers without it.
    alt: String,
    /// The stored data the drawing is built from. The source of truth.
    data: InkData,
    /// Any further metadata, name to value. Open-ended by design.
    meta: BTreeMap<String, String>,
    emoji: Vec<String>,
},
```

`InkData` holds:

- `strokes`: each stroke has its points (x, y, pressure), tool, colour, width and sensitivity;
- `bounds` and `offset`, as read from the source;
- `groups`: nested ink objects, each with its own strokes and offset;
- `raw`: the original bytes of the source ink object, unchanged, so a later reader can recover
  anything the parsed fields leave out.

`meta` is free-form. Known keys are documented; unknown keys survive a round trip untouched.

## 4. Storage

A drawing is stored as three files in the page's `assets` folder, named from the block's place
in the page (`drawing-N`):

| File | Holds | Who writes it | Who reads it |
|---|---|---|---|
| `drawing-N.ink` | `raw`, the original ink bytes | import, and any later save that keeps the source | round trip, recovery |
| `drawing-N.json` | `data` and `meta`, parsed and versioned | the model on every save | the editor and the serializers |
| `drawing-N.svg` | the rendered view | derived from `data`, rebuilt on save | page display, and as the fallback picture |

The `.json` file carries a schema version. The `.svg` file is a view and may be regenerated at
any time; the `.json` is the data we keep.

## 5. Page formats

Both formats link the same files, so the data is identical whichever format is read.

HTML:

```html
<figure class="drawing" data-ink="assets/drawing-3.json" data-raw="assets/drawing-3.ink">
  <img src="assets/drawing-3.svg" alt="Hand-drawn sketch">
</figure>
```

CommonMark:

```markdown
![Hand-drawn sketch](assets/drawing-3.svg)

[ink data](assets/drawing-3.json) · [original ink](assets/drawing-3.ink)
```

The CommonMark form keeps the picture line that readers already understand, and adds two links so
the data files are never orphaned. This replaces the current matrix entry `[Hand-drawn image]`
(text only) for ink drawings. Parity rule: the same three files exist for both formats; only the
markup around them differs.

## 6. Import

The importer maps each OneNote ink container to a `Drawing` block:

1. read the container's stroke list, bounds and offset (`crates/onenote`, ink reader);
2. write `drawing-N.ink` from the container's raw bytes;
3. write `drawing-N.json` from the parsed strokes, with metadata recording the source object
   identity and any property the parser did not map;
4. render `drawing-N.svg` from the strokes, using the rendering rules in
   `nc-uiux-drawing`'s ink scaling and edge treatment.

An ink object with no strokes is imported as an empty drawing with its raw bytes, so nothing is
dropped silently.

## 7. Tests

- Round trip, both formats: a `Drawing` written to HTML and to CommonMark reads back with equal
  `data`, `meta` and `raw`.
- Metadata: an unknown `meta` key survives a save and a reload.
- Import of the real samples: `desktop_missing_ink.one` produces 2 ink objects and 14 strokes, and
  `scaled_ink.one` produces 2 ink objects and 2 strokes. These are the counts the fork's reader
  reaches through page content, outline elements and outline groups (test
  `ink_samples_keep_their_stroke_counts`). Ink nested inside other embedded objects is not counted
  yet, so the import must be checked against those too.
- Synthetic ink: the generator gains an ink builder so ink cases can be generated the same way as
  images, and each is checked with onenote.rs before it is accepted.

## 8. Decisions (owner)

1. Keep the original ink bytes whenever we can (`raw` is preserved, not dropped).
2. The rendered `.svg` is stored in the page's assets folder, not rebuilt on open.
3. After import the drawing behaves as any drawing made in the app: editable, with the same
   object model. The imported object is kept as close to the app's own drawings as possible.
4. Be as comprehensive as possible and future ready: the matrix rows (`[Hand-drawn image]`,
   `ink.svg`) move to this design now, and the metadata map stays open-ended.

## 9. Status of work

Accepted. Implementation follows section 7; the page-format change lands with its tests.

## 10. Decision: both layers (owner, later)

Import writes each page's ink into the page's `ink.svg` through the app's normal drawing path, so
imported ink renders and edits like app-drawn ink. The original stroke data is also kept as a file in
the page folder (`ink-original.json`), as metadata. Nothing renders from that file; it is kept for
future use. Per-object `Drawing` blocks stay for drawings that must be separate objects.
