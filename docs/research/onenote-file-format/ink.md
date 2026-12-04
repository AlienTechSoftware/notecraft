# Ink in `.one` files

Date: 2026-12-04
Status: Read by `crates/onenote/src/ink.rs`. Checked against one real section (counts only).

[MS-ONE] does not describe ink. This note records what the reader relies on, where each fact
comes from, and what is assumed. No parser implementation code is copied.

## From public parser source (not in a Microsoft specification of the `.one` format)

Corroborated by
[onenote.rs](https://github.com/msiemens/onenote.rs/tree/master/crates/parser/src/one)
(MPL-2.0), read on 2026-12-03.

| Object | Index | Properties used |
|---|---|---|
| Ink container | `0x14` | `0x20003415` ink data; `0x14001C46`, `0x14001C47` scale (float); `0x14001C14`, `0x14001C15` offset |
| Ink data | `0x3B` | `0x24003416` strokes |
| Stroke | `0x47` | `0x1C00340B` path; `0x20003409` pen |
| Pen | `0x48` | `0x1C00340A` dimensions; `0x1400340C`, `0x1400340D` size (float); `0x1400340F` colour; `0x08003411` ignore pressure; `0x0C003413` raster operation; `0x0C003414` transparency |

## Published by Microsoft elsewhere

- The path is a count and then signed numbers in multi-byte form, as in Ink Serialized Format.
- Dimensions are named by the Tablet PC packet property GUIDs for X, Y and normal pressure.
- The colour is a COLORREF.
- Picture size on the page: `PictureWidth` `0x140034CD`, `PictureHeight` `0x140034CE` ([MS-ONE]).

## Seen in the real file

One section, 3 pages, 8,079 strokes, all read.

- A dimension record is 32 bytes: GUID, lower limit, upper limit, unit (2, centimetres),
  resolution (1000 for X and Y). So one unit is 0.01 mm.
- The path holds every X, then every Y, then every pressure, each as a first value and
  differences.
- A drawing also states its box, in half-inches, in `0x1400349E` onwards. It matched the decoded
  path for every drawing that had not been moved or resized. For moved or resized ones it is the
  box before the move, and position is `path * scale + offset`.
- All ink sat directly on the page. Ink inside an outline and grouped drawings were not present.

## Assumed, not verified

- A stroke is a highlighter when its raster operation is 9 or its transparency is 128 or more.
  The file read had neither.
- A stroke with no colour is drawn in NoteCraft's black.
- A drawing's scaling thickens or thins its pen as well as moving its points: the width is
  multiplied by the mean of the two scales (the square root of their product).
- Ink inside an outline is placed from the outline's offset.
- Page positions look right numerically. They have not yet been compared with OneNote by eye.

## Not read

Handwriting recognition results, shapes as shapes (they arrive as their strokes), and replay
order or timing.
