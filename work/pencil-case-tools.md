# Pencil case: pens, shapes and solids

Status: phase 1 built on `feat/pencil-case-tools`, uncommitted. Phase 2 not started.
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

## Phase 2 (remaining)

- Line type per pen: solid, dashed, dotted. Shapes use the pen's line type.
- This changes the ink format (SVG readings and both page formats): design under `nc-dom-ser`
  first, with round-trip and format parity tests, then the owner's approval.
- Once a stroke can be dashed, a solid's hidden edges can become one dashed stroke each.

## Not covered

- The Welcome demo has no pencil case page (`demo: not_covered` in the product coverage).
- Android long press and a pen on a Windows tablet were not tried on a device.
