---
name: nc-uiux-dialogs
description: Create and review NoteCraft themed modal dialogs, confirmations, progress dialogs, privacy prompts, and error surfaces.
license: MIT
metadata:
  version: "0.0.20261024"
  related_skills: [nc-themes, nc-uiux-controls]
---

# nc-uiux-dialogs

## Job to be done

Design and verify NoteCraft modal dialogs with themed surfaces, explicit focus paths, safe actions, and documented dismissal.

Use this skill for any modal, confirmation, progress, privacy, warning, or error dialog.

## Rules

- Use the shared modal frame, title treatment, buttons, borders, and theme tokens.
- A modal must block background input, have a clear focus path, and close only through an explicit
  action or documented Escape behavior.
- Use one title only. Do not combine the native egui title bar with a second in-content title.
- Make destructive consequences and affected files clear before the primary action.
- Buttons must be label-proportional, padded, theme-colored, and visibly interactive on hover and
  press.
- Progress dialogs show current operation, progress, cancellation, and failure state without
  becoming transparent or gray.
- Privacy dialogs state what is collected, where it is stored, and whether anything is sent.
- Corruption-recovery dialogs distinguish reading recovered content from writing a repair. They
  identify the page, summarize loss or changes, explain the backup, and provide explicit repair,
  no-repair, and cancel actions.

## Spacing

Keep a dialog snug. It should look like a small, calm box, not a poster.

- Body padding: 10 points on every side (`modal_frame`). Do not go above 12.
- Title bar: 10 points across, 6 points top and bottom (`modal_title`).
- Between the message and the buttons: about 10 points. Between buttons: about 8.
- Width: as wide as the longest line of text needs, and no wider. Wrap long text instead of
  stretching the box.
- Keep the buttons on one row at the bottom, right-aligned, with the primary action last.
- Do not add a second title, a divider, or an icon just to fill space.

Test a new dialog at the smallest and largest window size, in both themes. If the padding
looks like empty room around the words, it is too big.

## Verification

Test opening, keyboard focus, Accept/Cancel or Deny, backdrop blocking, Escape, theme contrast,
and persistence of the decision where applicable.
