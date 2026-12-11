# RFCs

Design RFCs for NoteCraft, one folder per skill or kind. Each RFC is a
permanent, versioned record: its status, decisions and changelog live in the
document itself. RFC versions are independent of app versions.

| Folder | Kind | RFCs |
|---|---|---|
| [`dom-ser/`](dom-ser/) | The page document object model and its serialization | [0001](dom-ser/0001-notecraft-dom.md) (draft), [0002](dom-ser/0002-edit-render-modes.md) (draft, interim), [0003](dom-ser/0003-ink-drawing-block.md) (accepted) |
| [`uiux/`](uiux/) | UI and interaction decisions (ADRs) | [0001](uiux/0001-clipboard-boundary.md) (accepted) |
| [`release/`](release/) | Release, versioning and update decisions | [0002](release/0002-release-detection.md) (accepted in part) |
| [`architecture/`](architecture/) | Repository and product structure | [0001](architecture/0001-one-repo-separate-uis.md) (draft) |

## Rules

- One folder per skill or kind, named after the skill (for example `dom-ser`).
- File names are `<number>-<slug>.md`, numbered from 0001 within the folder.
- An RFC's status (Draft, Accepted, Superseded) is stated in its header table
  and updated there, never by moving the file.
- Changes to an RFC bump its own version and add a changelog row. App versions
  do not change an RFC's version.
- New RFC folders need the owner's approval, like any new `docs/` folder.
