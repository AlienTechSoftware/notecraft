# Documentation map

Status as of 2026-12-05. Paths are relative to the repo root. Check a document's own status line before
relying on it: a status older than the code means the document needs checking.

## Engineering reference (`docs/`)

| Document | Owns | Status note |
|---|---|---|
| `docs/architecture.md` | Crate layers (L0 to L6), what each crate does | Layer table enforced by `cargo xtask layers` |
| `docs/page-model.md` | The page model: blocks, containers, metadata | Check against `crates/model` |
| `docs/folder-format.md` | How notebooks, sections and pages are stored on disk | Check against `crates/store` |
| `docs/testing.md` | Test layers, UI tests, gates | Check against `xtask/` |
| `docs/coverage.json` | Coverage baseline per platform | Measured on the commit shown inside it |
| `docs/feature-parity.md` | Feature parity with OneNote | Check each row against the code |
| `docs/gaps.md` | Known gaps | Review at each release |
| `docs/control-protocol.md` | The control protocol | Check against `crates/engine` |
| `docs/mcp.md` | MCP server | Check against the MCP crate |
| `docs/prioritization.md` | How work is prioritised (S/F/U scoring) | Owner's framework |
| `docs/releasing.md` | How a release is cut | Pair with `nc-release-signoff` |
| `docs/ink-and-pressure.md` | Ink thickness, pressure and edges | Paired with `nc-uiux-drawing` |
| `docs/officeimo-bridge.md` | The OfficeIMO bridge (being removed) | Stale once the bridge is removed |
| `docs/onenote-migration-status.md` | Open items of the OneNote migration | Status 2026-12-04 |
| `docs/onenote-reader-replacement.md` | What replaced the bridge, and what is left | Status 2026-12-04 |
| `docs/rtl-in-word-and-onenote.md` | Right-to-left behaviour | Check against `nc-uiux-bidi` |
| `docs/printout-behavior.md` | Printing | Check against the print code |
| `docs/portable-export.md` | Export | Check against the export code |
| `docs/themes.md` | Themes | Pair with `nc-themes` |
| `docs/keyboard-shortcuts.md` | Keyboard shortcuts | Check against `crates/ui-egui` |
| `docs/note-windows.md` | Note windows | Check against the UI code |
| `docs/devx-performance.md` | Build and test timing | Check against `xtask` |
| `docs/testing-literal-text.md` | Literal text in tests | Pair with the text gate |
| `docs/v0.0.7-rc-plan.md` | Old release plan | Historical; do not extend |

## Product and user documentation

| Location | Owns |
|---|---|
| `docs/how-to/` | Task guides for users (`write-a-page.md`, `sync-a-notebook.md`, `draw-with-a-pen.md`, and others) |
| `docs/how-to/README.md` | Index of the guides |
| `docs/welcome-to-notecraft/` | The Welcome notebook |
| `docs/demo/` | Demo notebook sources and generator (`docs/demo/scripts`) |
| `docs/brand/` | Brand assets |
| `docs/screenshots/` | Screenshot set |

## Decisions and proposals

| Location | Owns | Status |
|---|---|---|
| `docs/rfc/uiux/` | UI and interaction decisions (ADRs: `0001-clipboard-boundary.md`) | Accepted records |
| `docs/rfc/release/` | Release and update decisions (`0002-release-detection.md`) | Accepted records |
| `docs/rfc/README.md` | RFC index | |
| `docs/rfc/ver.0.1.x/rfc-mve-v1-branching.md` | MVE architecture and the three-branch model for 0.1.x | **Draft for review; not adopted** |
| `docs/rfc/dom-ser/` | DOM serialization RFCs | |
| `SKILLS/nc-dom-ser/references/rfc-0001-notecraft-dom.md` | DOM model (RFC 0001) | Draft or accepted: check its status line |
| `SKILLS/nc-dom-ser/references/rfc-0002-edit-render-modes.md` | Edit and render modes (RFC 0002) | Interim draft; superseded by 0001 on acceptance |
| `SKILLS/nc-dom-ser/references/rfc-0003-ink-drawing-block.md` | Ink drawings as a block (RFC 0003) | Accepted by owner; implementation in progress |

## Research

| Location | Owns |
|---|---|
| `docs/research/README.md` | Index of research notes |
| `docs/research/onenote-file-format/` | Notes on the OneNote file format (ink, pages, properties) |

## Skills (design and architecture contracts)

| Skill | Scope |
|---|---|
| `SKILLS/nc-arch` | System architecture: crate relationships, ownership, data flow |
| `SKILLS/nc-arch-x-plat` | Cross-platform rule: branch per platform, never reduce to the common set |
| `SKILLS/nc-design-editor` | Editing, undo and redo for every change to page content |
| `SKILLS/nc-dom-ser` | HTML and CommonMark parity, with its RFCs and fidelity matrix |
| `SKILLS/nc-hl-design` | Feature and refactor design; has `references/` |
| `SKILLS/nc-design-controller` | MVC-aligned user actions (review against the MVE RFC) |
| `SKILLS/nc-design-artcraft-integration` | ArtCraft suite conventions |
| `SKILLS/nc-design-egui-integration` | egui boundaries, input, clipboard |
| `SKILLS/nc-info-search` | Search: today's scan and the planned hybrid search |
| `SKILLS/nc-prod` | Product requirements: local files, format parity, OneNote behaviour, import |
| `SKILLS/nc-release-signoff` | Pre-release checks, including the OneNote matrix |
| `SKILLS/nc-ua` | User-facing product coverage and demo notebook |
| `SKILLS/nc-themes` | Theme tokens, contrast and states |
| `SKILLS/nc-runtime-diagnostics` | Runtime failures from logs, with privacy |
| `SKILLS/nc-code-rust` | Rust conventions |
| `SKILLS/nc-devx` | Local setup, lint, test, run |
| `SKILLS/nc-devx-docs` | This skill: documentation standard and the map |
| `SKILLS/nc-uiux-*` | Dialogs, controls, keys, icons, drawing, bidi, i18n, z-order, testing, features |

## Where a new document goes

- A decision that is settled and small: `docs/rfc/architecture/NNNN-title.md`.
- A proposal for review: `docs/rfc/<line>/rfc-<name>.md`, with a status line that says "Draft".
- A design contract that code must follow: a skill under `SKILLS/`.
- A how-to for users: `docs/how-to/`, and link it from `docs/how-to/README.md`.
- Work in progress: a dated status document, linked from the index.
