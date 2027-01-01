# RFC 0004: Co-authoring and conflict resolution with Loro

| Field | Value |
|---|---|
| RFC | 0004 |
| Title | Co-authoring and conflict resolution with Loro |
| Status | Draft, for owner review. The library choice (Loro) is the owner's decision (section 6). The design is not accepted. |
| Version of this RFC | `collab-rfc 0.1-draft` |
| Versioning | Independent of the app version. This RFC's version changes only when this document changes. |
| Owner | The NoteCraft owner. Working skills: `nc-dom-ser`, `nc-design-editor`, `nc-arch`. |
| Affects | `crates/formats` (block model), `crates/store` (page folder), `crates/engine` (save and load), `crates/ui-egui` (editor history), `docs/folder-format.md`, `docs/note-windows.md` |
| Related | issue #1348 (decision record), issue #314 (self-hosted sync), issue #862 (cloud sync gaps), issue #1286 (single instance), RFC 0001, [`page-model.md`](../../page-model.md), [`folder-format.md`](../../folder-format.md), [`note-windows.md`](../../note-windows.md) |

---

## 1. Summary

NoteCraft will use Loro, an MIT-licensed CRDT library written in Rust, to let several windows,
devices and people edit the same page and merge their changes without losing work.

Three lines hold the design together:

- **Folders stay the tree.** Notebooks, section groups, sections and pages remain plain folders.
  The CRDT lives inside a page, never above it.
- **The page file stays the truth for readers.** `index.html` or `index.md` is still written as
  today, from the merged result, so any editor, backup tool or sync tool can read it.
- **Edits that need undo and redo go through the Editor.** Editor commands produce the CRDT
  changes and register them in the Editor's history. No other path writes to the page document.

## 2. Motivation

- Two windows in one app can already edit one page. `note-windows.md` describes a block-level
  merge: edits to different blocks join, and anything else asks the user. It works inside one
  process only.
- A second copy of the app, or a second device through a folder sync tool, has no merge. The
  sync tool keeps two copies (`index (1).html` and similar), and `notecraft-cli check` reports
  them. The user has to choose by hand.
- `folder-format.md` section 10 lists "a portable sync and conflict model" as not yet defined.
- Issues #314 and #862 ask for reliable sync across devices and, later, work with other people.
  Issue #1286 (single instance) reduces accidental second copies on one machine but does not
  help across devices.

## 3. Goals and non-goals

### 3.1 Goals

1. Edits to the same page from several windows, processes, devices or people merge. Nothing is
   silently lost.
2. It works over whatever folder sync the user already uses, with no account and no NoteCraft
   server.
3. It works offline. Edits made apart merge later.
4. The on-disk format stays open and readable without NoteCraft.

### 3.2 Non-goals for this RFC

- Live transport between devices, presence and remote cursors. Section 7.11 notes the options;
  a later RFC decides.
- Accounts, sharing permissions and a server.
- Putting the notebook tree in a CRDT.
- Replacing the page version snapshots in `.notecraft/versions`.

## 4. Requirements

| # | Requirement |
|---|---|
| R1 | Concurrent edits to different parts of a page merge without a prompt. Edits to the same part keep both sides or merge by a documented rule. No silent loss. |
| R2 | Notebooks, section groups, sections and pages stay plain folders (`folder-format.md` section 1). |
| R3 | `index.html` or `index.md` is always written from the merged result and stays readable by any tool. |
| R4 | Works over any folder sync tool. NoteCraft must not cause the tool to make conflict copies. |
| R5 | Offline first. No account, no server. |
| R6 | Every edit that needs undo and redo is an Editor command and registers in the Editor's history. Undo takes back this author's own edits only. |
| R7 | Permissive licence that `deny.toml` accepts, a Rust core, active upkeep, and no UI dependency below layer L6. |
| R8 | Storage stays bounded. History can be trimmed, and a page's collaboration data has a size limit like the page file. |
| R9 | Edits made outside NoteCraft (the code view, another editor) are taken in as edits, not lost or overwritten. |
| R10 | Protected sections seal the collaboration data as they seal the page. |
| R11 | Cross-platform. No OS-specific behaviour. |
| R12 | Blocks and pages have ids that are unique across devices (the ULID change already planned in `folder-format.md` section 3). |

## 5. Options considered

### 5.1 Libraries

Checked on crates.io and in each project's documentation on 2026-12-31.

| | Loro | Automerge | Yrs (Rust port of Yjs) |
|---|---|---|---|
| Licence | MIT | MIT | MIT |
| Latest release | 1.21.4 (2026-12-29) | 0.13.0 (2026-12-18) | 0.28.2 (2026-11-19), pre-1.0 |
| Written in | Rust | Rust | Rust port of a JavaScript library |
| Rich text | Yes, text with marks | Yes, marks plus block markers | Yes, text and XML-style types |
| Move a block | Yes, movable list and movable tree | No, delete and insert again | No, delete and insert again |
| Tree type | Yes, movable tree | No | XML-style tree for web editors |
| Undo per author | Yes (`UndoManager`) | Not built in | Yes (undo manager) |
| History | Full, can be trimmed (shallow snapshot) | Full, always kept | Deleted content dropped by default (garbage collection) |
| Time travel and branches | `checkout`, `fork` | Yes, by change hashes | Snapshots, only with garbage collection off |
| Sync between devices | Bytes in and out; transport is ours | Sync protocol built in; Rust repo layer `samod` is pre-1.0 | State vectors and updates; largest JavaScript tooling |
| Crates pulled in (normal deps) | about 132 | about 54 | not measured |
| Fit for NoteCraft | Best | Good fallback | Weakest |

Other language bindings were not checked and are left out on purpose.

### 5.2 Ruled out

- **diamond-types**: plain text only; last release in 2022.
- **Operational transformation**: needs a central server to order edits, which breaks R5.
- **Three-way merge of whole page files**: this is what the window merge does today. It needs a
  common base that a folder sync tool does not keep, and it cannot merge two edits in the same
  block. It stays as the in-process behaviour until Stage 1 replaces it.

### 5.3 Measured

A page of about 3 KB of text was typed one character per change, a fifth of it typed over, then
two peers edited the start of the page at the same time and exchanged changes. Loro 1.21.4 and
Automerge 0.13.0, release build.

| | Loro | Automerge |
|---|---|---|
| Both peers ended with the same text | yes | yes |
| Saved document | 3,936 bytes | 3,249 bytes |
| Saved with history trimmed | 3,314 bytes | not offered |
| One peer's change sent to the other | 117 bytes | 153 bytes |

One page and one run. Section 9 asks for the full measurement.

### 5.4 Metadata files

`_node.toml` and other small key and value files are rarely edited at the same time. They do not
need a CRDT. A per-key rule (newest change wins, with a three-way merge when a base is known) is
enough and keeps them plain text.

## 6. Decision

**Loro** (owner, 2026-12-31). Reasons:

1. Blocks, boxes and table rows can be moved without a concurrent edit creating a copy or being
   lost, because Loro moves items instead of deleting and inserting them.
2. Undo per author (R6) is in the library.
3. History can be trimmed (R8), and `checkout` and `fork` fit page versions later.
4. It is Rust first, MIT, and released often.

Automerge is the fallback if the prototype (section 9) fails on Loro. Yrs is revisited only if
NoteCraft needs to talk to existing Yjs servers.

## 7. Design

### 7.1 Folders stay the tree

Creating, moving, renaming and deleting notebooks, sections and pages stay folder operations, as
`folder-format.md` defines them. A folder sync tool already carries them. A CRDT tree above the
page would be a second source of truth for the same structure and would break R2.

### 7.2 One collaboration folder per page, one file per writer

```text
my-page/
  index.html                  the page file, written from the merged result
  .notecraft/
    collab/
      <device-id>.loro        changes made on one device; only that device writes it
      <device-id>.loro
    versions/                 unchanged
```

- Each install gets a random device id, kept in the global settings file (never inside a
  notebook, as `folder-format.md` section 7 requires).
- A device writes only its own file. Two devices never write the same file, so a sync tool has
  nothing to make a conflict copy of (R4).
- On open, NoteCraft reads every file in `collab/`, merges them, and shows the result. On save, it
  appends its own changes to its own file and writes the page file from the merged document.

### 7.3 What the page document holds

- The page's blocks as a movable list. Each block is a map: a stable id, its kind, its attributes,
  and its text as Loro rich text with marks for bold, italic, links and the rest.
- Boxes as a movable list, each naming its blocks by id.
- Ink stays in its own files (`page-model.md` section 5). The document holds the list of ink
  files and, per drawing, a map of stroke id to stroke. Adding and erasing strokes merge cleanly.
- Tables as a list of rows, each a list of cell blocks. How a new row and a new column made at the
  same time meet is open (section 11).

The mapping code lives in a crate at layer L2 or below, with no UI dependency (R7).

### 7.4 Editor, undo and redo

- Every change to page content is an Editor command, as `nc-design-editor` requires. The command
  turns the user's action into Loro changes and registers them in the Editor's history.
- Undo and redo use Loro's `UndoManager` for the local device, so Undo takes back only this
  author's edits, never another person's.
- The current history stores whole page states. It stays until Stage 1 lands, so undo behaves the
  same during the migration.
- Nothing else writes to the page document. A change that skips the Editor is a bug.

### 7.5 Edits made outside NoteCraft

When the page file on disk does not match what the merged document would write, the difference
is applied as a local edit: changed blocks first, then the text inside a changed block. The file
is not overwritten blindly (R9).

### 7.6 Size and history

- Each device file is compacted from time to time into a trimmed snapshot. The rule (age, size
  or both) is set by the prototype.
- The collaboration folder counts toward the page's size limit, as the page file does today.

### 7.7 Protected sections

A locked section seals its pages' collaboration files with the page. Nothing in `collab/` stays
readable while the section is locked (R10).

### 7.8 Page versions

`.notecraft/versions` keeps working as today. Using Loro's `checkout` for versions is a possible
later change, not part of this RFC.

### 7.9 Ids

Block and page ids must be unique across devices before Stage 2. The ULID change planned in
`folder-format.md` is a prerequisite.

### 7.10 Metadata

`_node.toml` and other key and value files follow section 5.4, outside the CRDT.

### 7.11 Live transport (later)

Stage 2 carries changes through files only. Live editing between devices needs a transport, for
example a peer-to-peer QUIC library or a small relay that forwards Loro updates. That choice,
with presence, cursors and encryption in transit, is for a later RFC.

## 8. Stages

Each stage ships and runs without issues before the next starts. No later stage is authorized by
this RFC.

| Stage | What | Done when |
|---|---|---|
| 0 | Prototype outside the workspace (section 9) | The owner accepts the measurements |
| 1 | Windows and processes on one machine share a page through `collab/` | The window merge in `note-windows.md` is replaced and its tests pass on the new path |
| 2 | Devices through a folder sync tool | Two machines edit one notebook offline and merge with no conflict copies |
| 3 | Live transport | A separate RFC |

## 9. Prototype plan (Stage 0)

A crate under `poc/`, not part of the workspace, like the earlier notebook proof of concept.

1. Turn the block model into a Loro document and back. Round-trip every Welcome notebook page in
   both formats and compare the page files.
2. Simulate two devices on one shared folder: the same paragraph, different paragraphs, a moved
   block, a delete against an edit, a table cell, and ink strokes. Check that both sides converge
   and the written HTML and Markdown stay valid.
3. Measure file growth over a simulated week of typing, with and without trimming, and load time
   for a large page. Run the same tests on Automerge for comparison.
4. Wire `UndoManager` behind one Editor command (typing) and check that Undo takes back only this
   window's edits.
5. Run `cargo deny` with Loro added and list any licence or advisory findings.

## 10. Risks

- Loro's dependency tree is larger than Automerge's. `cargo deny` must pass before Stage 1.
- The on-disk Loro format must stay readable across Loro versions. The prototype checks what the
  project promises and pins the version.
- A bug in the mapping can make the page file and the document disagree. The round-trip tests in
  section 9 guard against it, and the page file is always written from the document.
- Tables and boxes have the hardest merge rules. They may need their own rules on top of the
  library.

## 11. Open questions

1. Table merges: a new row and a new column made at the same time.
2. Compaction rule for device files: by age, size or both.
3. Whether the page title moves into the document or stays in the page head.
4. How a device that has been offline for a long time, with trimmed history elsewhere, rejoins.

## 12. What was checked

- Checked on 2026-12-31: crates.io versions, dates and licences for loro, automerge and yrs; the
  Loro API on docs.rs (`UndoManager`, `LoroTree`, marks, `fork`, `checkout`, shallow snapshots);
  the Automerge 3 release notes and rich text documentation; the yrs documentation; the samod
  documentation; the measurement in section 5.3. In the published source: loro 1.21.4 has
  `LoroMovableList::mov`, `LoroTree::mov` and `UndoManager`; automerge 0.13.0 has no move
  operation and no undo API (only `rollback` of changes not yet committed).
- Not checked: other language bindings, Loro's format stability promise, the yrs sync and
  awareness modules, and how each library handles two peers moving the same block at once (from
  the documentation only).

## 13. Changelog of this RFC

| Version | Date | Change |
|---|---|---|
| `collab-rfc 0.1-draft` | 2026-12-31 | First draft. Records the owner's choice of Loro. |
