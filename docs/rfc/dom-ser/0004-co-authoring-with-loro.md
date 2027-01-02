# RFC 0004: Co-authoring and conflict resolution with Loro

| Field | Value |
|---|---|
| RFC | 0004 |
| Title | Co-authoring and conflict resolution with Loro |
| Status | Draft, for owner review. The library choice (Loro) is the owner's decision (section 6). The design is not accepted. |
| Version of this RFC | `collab-rfc 0.7-draft` |
| Versioning | Independent of the app version. This RFC's version changes only when this document changes. |
| Owner | The NoteCraft owner. Working skills: `nc-dom-ser`, `nc-design-editor`, `nc-arch`. |
| Affects | `crates/formats` (block model), `crates/ui-egui` (editor history), a new mapping crate at L2 or below |
| Related | issue #1348 (decision record), issue #314 (self-hosted sync), issue #862 (cloud sync gaps), issue #1286 (single instance), RFC 0001, [`page-model.md`](../../page-model.md), [`folder-format.md`](../../folder-format.md), [`note-windows.md`](../../note-windows.md) |

---

## 1. Summary

NoteCraft will use Loro, an MIT-licensed CRDT library written in Rust, to let several windows,
devices and people edit the same page and merge their changes without losing work.

This RFC records the requirements, the options compared and the choice of Loro, and how Loro fits
the page model and the Editor. Where Loro's data is stored on disk and how it travels between
processes and devices is left to a later RFC, written after the prototype (section 9).

Three lines hold the design together:

- **Folders stay the tree.** Notebooks, section groups, sections and pages remain plain folders.
  The CRDT lives inside a page, never above it.
- **The page file stays readable.** `index.html` or `index.md` is still written as today, from the
  merged result, so any editor, backup tool or sync tool can read it.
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

- Where Loro's data is stored on disk, how it reaches other processes and devices, and how
  conflict copies and late files are handled. Section 8 lists what the storage RFC must answer.
- Live transport between devices, presence and remote cursors.
- Accounts, sharing permissions and a server.
- Putting the notebook tree in a CRDT.
- Replacing the page version snapshots in `.notecraft/versions`.

## 4. Requirements

| # | Requirement |
|---|---|
| R1 | Concurrent edits to different parts of a page merge without a prompt. Edits to the same part keep both sides or merge by a documented rule. No silent loss. |
| R2 | Notebooks, section groups, sections and pages stay plain folders (`folder-format.md` section 1). |
| R3 | `index.html` or `index.md` is always written from the merged result and stays readable by any tool. |
| R4 | Works over any folder sync tool. NoteCraft's own collaboration data never gives the tool a reason to make a conflict copy. The page file stays a plain file that any device may write, so a tool can still copy it; when it does, no work is lost. The storage RFC says how (section 8). |
| R5 | Offline first. No account, no server. |
| R6 | Every edit that needs undo and redo is an Editor command and registers in the Editor's history. Undo takes back this author's own edits only. |
| R7 | Permissive licence that `deny.toml` accepts, a Rust core, active upkeep, and no UI dependency below layer L6. |
| R8 | Storage stays bounded. History can be trimmed. |
| R9 | Edits made outside NoteCraft (the code view, another editor) are taken in as edits, not lost or overwritten. |
| R10 | Protected sections seal the collaboration data as they seal the page. |
| R11 | Cross-platform. No OS-specific behaviour. |
| R12 | Blocks and pages have ids that are unique across devices (the ULID change already planned in `folder-format.md` section 3). |
| R13 | NoteCraft creates as few files of its own as it can in the user's folders, and every file it does create has a documented way to be removed. |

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
  block. It stays as the in-process behaviour until the new path replaces it.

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

### 7.2 What the page document holds

- The page's blocks as a movable list. Each block is a map: a stable id, its kind, its attributes,
  and its text as Loro rich text with marks for bold, italic, links and the rest.
- Boxes as a movable list, each naming its blocks by id.
- Head lines as a key and value map. Lines that name blocks by their position, such as `justify`
  and `columns` (`page-model.md` section 2), are stored per block id instead, and the positions
  are computed when the page file is written.
- Ink stays in its own files (`page-model.md` section 5). The document holds, per drawing, a map
  of stroke id to stroke, so adding and erasing strokes merge cleanly.
- Tables as a list of rows, each a list of cell blocks. How a new row and a new column made at the
  same time meet is open (section 11).
- Attachments and pictures: the block holds the file's name and its attributes. The file itself
  stays an ordinary file in the page folder and is not in the document. Two devices that add files
  with the same name are a storage question (section 8).
- Math, code and diagram blocks hold their source as plain text without marks, so two people
  editing one formula or one diagram merge by characters, as in any text. Whether the result is
  still valid source is checked when the block is drawn, as today.

A page whose markup does not survive the trip through blocks is already read-only in the live
view today (`page-model.md` section 3). Collaboration keeps that rule: such a page is not given a
page document, its file is never rewritten from one, and NoteCraft says why. It takes part again
once the markup is fixed in the code view. R3 and R9 apply to the pages that do round-trip.

The mapping code lives in a crate at layer L2 or below, with no UI dependency (R7).

### 7.3 Editor, undo and redo

- Every change to page content is an Editor command, as `nc-design-editor` requires. The command
  turns the user's action into Loro changes and registers them in the Editor's history.
- Undo and redo use Loro's `UndoManager` for the local author, so Undo takes back only this
  author's edits, never another person's.
- The current history stores whole page states. It stays until the new path replaces it, so undo
  behaves the same during the migration.
- Nothing else writes to the page document, with one exception: an edit made outside NoteCraft
  (R9) is taken in by a single import step that the Editor owns. The import is recorded as its own
  history entry, separate from the local author's undo. When and how the import runs is a storage
  question (section 8, question 4).
- A change that skips the Editor, or the import step, is a bug.

### 7.4 Page versions, ids and metadata

- `.notecraft/versions` keeps working as today. Using Loro's `checkout` for versions is a possible
  later change.
- Block and page ids must be unique across devices before pages merge across devices. The ULID
  change planned in `folder-format.md` is a prerequisite.
- `_node.toml` and other key and value files follow section 5.4, outside the CRDT.
- Each running copy of NoteCraft picks a random Loro peer id when it starts and never stores it.
  A cloned machine, or settings restored on a second device, therefore never shares a peer id
  with another writer, which would corrupt a merge.

## 8. Left to the storage RFC

A later RFC, written with the results of the prototype, decides where Loro's data lives and how it
moves. It must answer at least these questions, which came up in review of earlier drafts of this
RFC:

1. Where the collaboration data is kept, and how few extra files that needs (R13).
2. How processes on one device and devices on one synced folder avoid overwriting each other's
   changes, including during compaction.
3. How two devices that first open the same page offline avoid two copies of every block.
4. How a page file that arrives before or after its collaboration data, or was edited by hand, is
   told apart from an ordinary rendering.
5. What happens to conflict copies that a sync tool makes of the page file and ink files, and how
   `notecraft-cli check` reports the ones that remain (today it does not report ink copies).
6. How far history can be trimmed without stranding a device that has been offline.
7. How protected sections, which are one sealed file, are handled.
8. What the stored history reveals. Loro keeps deleted text, peer ids and times until history is
   trimmed, so a shared or synced notebook carries more than the page shows. The storage RFC says
   what is kept, for how long, and how a user removes it.
9. Two devices that add an attachment with the same file name.

Earlier drafts of this RFC (up to `collab-rfc 0.4-draft`, in this pull request's history) held one
possible answer to each. They are a starting point for that RFC, not a decision.

## 9. Prototype plan

A crate under `poc/`, not part of the workspace, like the earlier notebook proof of concept.

1. Turn the block model into a Loro document and back. Round-trip every Welcome notebook page in
   both formats and compare the page files.
2. Merge two documents in memory: the same paragraph, different paragraphs, a moved block, a
   delete against an edit, a table cell, ink strokes, and a justified block next to an insert.
   Check that both sides converge and the written HTML and Markdown stay valid.
3. Move the same block on both sides at once, to different places, and move one block while the
   other side edits it. Check that the block appears once and no edit is lost. This is the first
   reason for choosing Loro (section 6) and is not yet checked (section 12).
4. Measure document size over a simulated week of typing, with and without trimming, and load
   time for a large page. Run the same tests on Automerge for comparison.
5. Measure the cost of the dependency: the size of the release app, of a WebAssembly build, and
   clean and incremental build times, with Loro added and with Automerge added. About 132 crates
   against about 54 is the real price of the choice, so it needs numbers.
6. Wire `UndoManager` behind one Editor command (typing) and check that Undo takes back only this
   author's edits.
7. Run `cargo deny` with Loro added and list any licence or advisory findings.

## 10. Risks

- Loro's dependency tree is larger than Automerge's. `cargo deny` must pass before it is added.
- The on-disk Loro format must stay readable across Loro versions. The prototype checks what the
  project promises and pins the version.
- A bug in the mapping can make the page file and the document disagree. The round-trip tests in
  section 9 guard against it.
- Tables and boxes have the hardest merge rules. They may need their own rules on top of the
  library.

## 11. Open questions

1. Table merges: a new row and a new column made at the same time.
2. Whether the page title moves into the document or stays in the page head.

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
| `collab-rfc 0.2-draft` | 2027-01-01 | Review fixes: one file per writer so processes on one device never share a file; a deterministic base for the first open; page files record the version they were rendered from, so late files are not taken as hand edits; head lines and markup outside the block model; conflict copies of rendered files; locked sections excluded from automatic merging. R4 and the Stage 2 condition now expect conflict copies of rendered files. |
| `collab-rfc 0.3-draft` | 2027-01-01 | Second review fixes: two different bases are detected and kept apart; the same hand edit seen on two devices is added once; a page with collaboration data never gets a second base; a trimmed recorded version keeps the file and asks; block-position head lines are stored per block id; ink files record their version; compaction removes the older snapshot and trims only history no device still needs. |
| `collab-rfc 0.4-draft` | 2027-01-01 | Third review fixes: the split of two bases is deterministic and lasting; a shared hand edit is built from the recorded version on a fork; a device whose edits rest on trimmed history is kept as a sibling page, never dropped. |
| `collab-rfc 0.5-draft` | 2027-01-01 | Trimmed to the owner's request: requirements, options, the choice of Loro, the page document and the Editor. Storage on disk and sync between processes and devices move to a later RFC (section 8). R13 added: as few extra files as possible, each with a way to be removed. |
| `collab-rfc 0.6-draft` | 2027-01-01 | A page whose markup does not survive the trip through blocks stays out of collaboration and is never rewritten (section 7.2). |
| `collab-rfc 0.7-draft` | 2027-01-01 | Review fixes: R4 states both halves (collaboration data never causes copies; copies of the page file lose no work); attachments, math, code and diagrams in section 7.2; outside edits enter through one import step; random peer id per running copy; history privacy and attachment names added to section 8; same-block moves and app size and build time added to the prototype. |
