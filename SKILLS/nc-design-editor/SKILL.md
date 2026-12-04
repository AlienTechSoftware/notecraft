---
name: nc-design-editor
description: Design and review how NoteCraft edits and content changes reach the editor, so every one of them is recorded in the editor's history and can be undone and redone. Covers page text, formatting, tables, images, ink, and any command that changes content.
---

# NoteCraft design editor

Use this skill when a change adds or alters anything that changes what a page contains:
typing, formatting, lists, tables, pictures, attachments, ink (draw, erase, select, move,
stretch, delete), tags, or a command that rewrites content. It works with
`nc-design-controller`, which decides where the action lives in MVC. This skill decides
how the change is recorded so undo and redo can take it back.

## Rule

Every edit or content change goes through the editor's history. If a change does not
register there, Undo does not reverse it, and that is a bug, whatever the feature.

- The text history is `crates/ui-egui/src/history.rs` (`undo`, `redo`, step records).
- The ink history is kept by `Pad` in `crates/ui-egui/src/inkpad.rs` (`undo_steps`,
  `redo_steps`, `settle`). It is separate from the text history.
- The window's `undo` and `redo` (`crates/ui-egui/src/app.rs`) pick between the two.

## What to check for any change

1. **Recorded once per user action.** A drag or a multi-frame edit is one step, not one per
   frame. Ink uses `settle`, which runs once no button is down. Text uses the step recorded
   when the edit completes.
2. **Reversible.** Undo puts back exactly what was there before, including the selection and
   caret where the text history records them.
3. **Redo restores it.** A new change after an undo clears the redo stack.
4. **Both kinds together.** When one action changes both ink and text (for example, Delete on
   a box with ink picked up), it is one step for the user only when the text and ink changes
   are recorded within 300 ms of each other. `app.rs` uses that timing test as a heuristic
   (`together` in `undo`), not a guarantee. Test the timing of each such action.
5. **Pages without an open pad.** Check that the change still registers when the page has no
   ink pad yet. The ink pad is created when the page is shown.
6. **Derived data stays off the history.** OCR overlays and detected text change what is
   shown, not the page, so they are not undo steps. Moving them into the content is an edit
   and is recorded (see `nc-uiux-features`).

## Known gaps to check before changing anything

- **Lasso delete and held-ink delete.** `Pad::delete_held` marks the change and `settle`
  records it. Verify with a test before assuming it works. The user report that prompted
  this skill was that some edits did not appear in the editor.
- **Choosing between the two undos.** `app.rs` undoes whichever kind of change came last.
  Two changes close together can take the wrong one back. Test that sequence.
- **Redo for ink.** `draw-ribbon-current-state.md` lists a planned redo stroke. Check the
  current state before relying on it.

## Review checklist

- Does the action reach `history.rs` or `Pad::settle`? Name the call in the review.
- Is there a test that does the action, then Undo, then checks the page is back the way it
  was, and then Redo? Write one for each new action kind.
- Does the action record a step when it is cancelled half way? It should not, unless the
  change was already made.
- Does the change survive closing and reopening the page?

## Related skills

- `nc-design-controller`: where the action sits in MVC and which command it uses.
- `nc-uiux-drawing`: ink behaviour, lasso and selection.
- `nc-uiux-features`: when derived data becomes an undoable edit.
- `nc-prod`: principle 6, the product rule for undo.
