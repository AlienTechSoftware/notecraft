# Pencil case: pens, shapes and solids

Status: phase 1 committed on `feat/pencil-case-tools` (86c79d4b). Phase 2 built, uncommitted.
Date: 2026-12-19

## Goal

The owner wants the pencil case to hold what writing, note taking and drawing need: pens of
every kind in their own colours, shapes, solids and erasers, not mostly ribbon commands. The
owner's screenshots were illustrations only; the case keeps NoteCraft's style.

## Decisions from the owner interview

- Balanced use: writing, drawing shapes and marking documents.
- Things go in from a + on the case and from Customize Pencil Case.
- Each colour is a pen of its own; there is no separate row of colour swatches.
- The pen editor shows kind, thickness in millimetres, colour, a sample stroke and Save as New
  Pen. Line type (solid, dashed, dotted) is phase 2.
- No stroke stabilisation slider: NoteCraft has none, so none is added.
- Flat and solid shapes. A shape is drawn with the pen in hand. A solid's hidden edges are
  always dashed.
- A new case is empty. It keeps its floating, docking and folding behaviour.
- At most 48 things; a longer case scrolls.
- Two phases, one pull request each.

## Phase 1 (built)

- `notecraft_ink::shapes`: 16 more shapes (double arrow, parallelogram, trapezoid, pentagon,
  hexagon, octagon, 2D and 3D axes, cube, cuboid, cylinder, cone, sphere, triangular prism,
  triangular and square pyramid). `strokes` gives every line of a shape; hidden edges come as
  dashes, each a short stroke, because the ink format has no dashed line.
- `inkpad`: a shape of several lines is laid down as one new group, so it is picked up as one,
  and is one undo step.
- `pencil_case`: `shape=<id>` items; the engine checks them; 48 at most.
- The window: the + panel and Customize Pencil Case share tabs (Pens, Shapes, Erasers,
  Commands); the pen editor; thickness under each pen in mm; the case scrolls.
- Strings in all 24 catalogs.

Changing a pen's kind keeps its thickness, except between a highlighter and a pen, which take
the new kind's own thickness. Save as New Pen puts the edited pen back as it was and adds the
change as a new pen.

## Phase 2 (built)

The owner approved the design and its four proposals on 2026-12-19.

- `notecraft_ink::LineType` (solid, dashed, dotted) on `Stroke` and on `Nib`. A nib writes it as
  an optional fourth field, `pen:#d02121:30:dashed`; solid writes the three fields older builds
  read. Older builds drop only a dashed or dotted pen.
- `ink.svg`: `nc:line` on a dashed or dotted path, and the `d` holds one closed subpath per dash
  or dot, so other programs draw it dashed. `nc:dabs` stays one unbroken line. Page files do not
  change. A solid stroke writes exactly what it did, so `demo-check` stays identical.
- `shape::pieces` cuts the ribbon a stroke already has: dash 3 widths (at least 4 pt) and gap 2
  widths (at least 3 pt), round ends included; a dot is the pen's width, every 2 widths. A brush
  tapers over the whole stroke. The SVG writer and the screen both use it.
- Erasing a part keeps the line type on both pieces; a gap still picks the stroke.
- Shapes take the pen's line type; a solid's hidden edges are one dashed stroke each (a cube is
  now 6 strokes, not dozens of short dashes). Solids drawn in phase 1 stay as they were.
- Line type row in the case pen editor and in the ribbon's Modify Tool. Choosing a pen with ink
  picked up restyles its line type as well (`Pad::restyle_held`).
- A pen in the case with a line type is named so, for example "Pen black, Dashed".
- Strings in all 24 catalogs: `ui.line_type`, `ui.line_solid`, `ui.line_dashed`, `ui.line_dotted`,
  `ui.pen_line`.

- Owner follow-up, 2026-12-19: the case uses NoteCraft's own drawings (a shape as the Shapes
  group draws it, `ribbon::paint_shape_glyph`; an eraser as the rack draws it,
  `ribbon::paint_eraser`). Axes are drawn x red, y green, z blue whatever the pen. Draw >
  Pencil Case is a big button beside Add, in place of the small one under the pressure wedge.
  There is no pencil case icon in the icon set, so it shows the existing pen icon.

## Not covered

- The Welcome demo has no pencil case page (`demo: not_covered` in the product coverage).
- Android long press and a pen on a Windows tablet were not tried on a device.
