# RFC 0004: Co-authoring and conflict resolution with Loro

| Field | Value |
|---|---|
| RFC | 0004 |
| Title | Co-authoring and conflict resolution with Loro |
| Status | Draft, for owner review. The library choice (Loro) is the owner's decision (section 6). The design is not accepted. |
| Version of this RFC | `collab-rfc 0.4-draft` |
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

- Live transport between devices, presence and remote cursors. Section 7.12 notes the options;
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
| R4 | Works over any folder sync tool. The collaboration data itself never gives the tool a reason to make a conflict copy. Conflict copies of files rendered from it (the page file, ink files) are expected; NoteCraft recognises them and removes them only when they hold no edit that the merged document lacks (section 7.6). |
| R5 | Offline first. No account, no server. |
| R6 | Every edit that needs undo and redo is an Editor command and registers in the Editor's history. Undo takes back this author's own edits only. |
| R7 | Permissive licence that `deny.toml` accepts, a Rust core, active upkeep, and no UI dependency below layer L6. |
| R8 | Storage stays bounded. History can be trimmed, and a page's collaboration data has a size limit like the page file. |
| R9 | Edits made outside NoteCraft (the code view, another editor) are taken in as edits, not lost or overwritten. |
| R10 | Protected sections seal the collaboration data as they seal the page. Until a later RFC, locked sections are not merged automatically (section 7.8). |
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
      <device-id>/            only this device writes here
        <writer>-<n>.loro     one chunk of changes; created new, never rewritten
        snapshot-<n>.loro     a compacted snapshot (section 7.7)
      <device-id>/
    versions/                 unchanged
```

- Each install gets a random device id, kept in the global settings file (never inside a
  notebook, as `folder-format.md` section 7 requires).
- A device writes only inside its own folder. Two devices never write the same file, so the
  collaboration data gives a sync tool nothing to make a conflict copy of (R4).
- Every running copy of NoteCraft is a separate writer with its own Loro peer id, even on one
  device. A writer never changes a file that exists: each save creates a new chunk file with a
  name no other writer can pick, using the standard library's create-new open, which fails
  rather than replaces. Two processes on one device therefore never write the same file, and no
  cross-process lock is needed. The single-instance work in issue #1286 makes a second process
  rarer but is not relied on.
- On open, NoteCraft reads every file in `collab/`, merges them, and shows the result. On save, it
  writes its new chunk and then writes the page file from the merged document.

### 7.3 Starting from an existing page

The first time a page is opened with collaboration on, its current page file becomes the base
state. Two devices may do this offline, from the same page file, before either has seen the
other's files. Their bases must not become two copies of every block.

Rule: the base is built deterministically. It uses a reserved peer id derived from the page id
and a hash of the page file's bytes, and the same fixed change numbers and timestamps on every
device. Two devices that start from the same page file produce identical changes with identical
ids, and Loro keeps one copy of a change it already has.

This rule applies only to a page that has no collaboration data yet. A page that already has
`collab/` data never gets a second base (section 7.6, case 4).

**Two different bases.** If two devices start offline from different page files (one was edited
by hand first), their bases have different peer ids and both hold the original blocks. Merging
them could copy those blocks. NoteCraft recognises this case, because the merged document then
holds more than one base peer id, and does not merge the page automatically. The rule is
deterministic, so every device reaches the same result on its own and no shared decision file is
needed:

- The base with the lowest peer id stays with the page.
- Every change that depends on another base belongs to a sibling page. Its page id is derived
  from the page id and that base's peer id, so two devices never make two sibling pages for the
  same base.
- NoteCraft moves the device folders whose changes depend on the other base into the sibling
  page's `collab/` folder, and says so (the same recovery as **Keep my edits as a new page** in
  `note-windows.md`). Both histories are kept.
- A chunk that arrives later and depends on the other base is moved the same way, so the split is
  never made twice and later edits reach the page they belong to.

This needs two offline first opens of one page from different files, so it should be rare.

The prototype must show that Loro merges two identical base states into one, and that two
different bases are detected (section 9).

### 7.4 What the page document holds

- The page's blocks as a movable list. Each block is a map: a stable id, its kind, its attributes,
  and its text as Loro rich text with marks for bold, italic, links and the rest.
- Boxes as a movable list, each naming its blocks by id.
- Ink stays in its own files (`page-model.md` section 5). The document holds the list of ink
  files and, per drawing, a map of stroke id to stroke. Adding and erasing strokes merge cleanly.
- Tables as a list of rows, each a list of cell blocks. How a new row and a new column made at the
  same time meet is open (section 11).

The mapping code lives in a crate at layer L2 or below, with no UI dependency (R7).

### 7.5 Editor, undo and redo

- Every change to page content is an Editor command, as `nc-design-editor` requires. The command
  turns the user's action into Loro changes and registers them in the Editor's history.
- Undo and redo use Loro's `UndoManager` for the local device, so Undo takes back only this
  author's edits, never another person's.
- The current history stores whole page states. It stays until Stage 1 lands, so undo behaves the
  same during the migration.
- Nothing else writes to the page document. A change that skips the Editor is a bug.

### 7.6 Edits made outside NoteCraft, and files that arrive late

A folder sync tool does not deliver the page file and the collaboration files together, so a page
file that differs from the merged document is not always a hand edit. Each page file that
NoteCraft writes records, in its head, the collaboration version it was rendered from (the Loro
frontiers, written as a short text value). On open:

1. **The recorded version is one this device has not received yet.** Another device wrote the
   page file and its chunk files have not arrived. NoteCraft shows the page from the page file,
   read-only for merging, and waits. Nothing is diffed and nothing is written until the chunks
   arrive.
2. **The page file matches what NoteCraft renders at its recorded version** (Loro `checkout`). It
   is an ordinary rendering, possibly older than the merged document. NoteCraft writes the page
   file again from the merged document. Nothing is taken in as an edit.
3. **The page file differs from the rendering at its recorded version.** Someone edited it by hand.
   The difference between that rendering and the file is applied as a local edit: changed blocks
   first, then the text inside a changed block. This is a three-way merge with a known base, so
   text that arrived from another device is neither deleted nor added twice (R9).
   Two devices may see the same hand-edited file. So that they do not both add the same edit,
   each device builds the edit the same way: it forks the document at the recorded version (Loro
   `fork_at`), applies the difference there under a peer id derived from the recorded version and
   a hash of the file's bytes, with fixed change numbers and timestamps and with the ids of new
   blocks derived from that hash and their position, and only then imports those changes into its
   current document. Both devices start from the same state and produce the same changes, whatever
   else each has merged since, and Loro keeps one copy.
4. **The page file has no recorded version.** If the page has no collaboration data, it predates
   collaboration and section 7.3 applies. If it has, another tool or a restore replaced the file.
   There is no known base to diff against, so deletions cannot be told from text that was never
   there. NoteCraft does not write the page file, keeps it as it is, and asks the user whether to
   take it in as the page (as a hand edit against the current document) or to keep it as a new
   sibling page.
5. **The recorded version can no longer be checked out,** because history before it was trimmed
   (section 7.7). NoteCraft treats the file as in case 4: it keeps the file, does not write over
   it, and asks the user.

Some hand edits fall outside the block model:

- **The page head.** Each head line is kept in the document as a key and value map, merged per key
  with the newest change winning. A changed head line is taken in that way. Head lines that name
  blocks by their position, such as `justify` and `columns` (`page-model.md` section 2), are the
  exception: the document stores them against the stable block ids, per block, and the positions
  are computed again each time the page file is written. A block inserted on one device then does
  not move a property set on another device to the wrong block.
- **Markup that does not survive the trip through blocks.** The page is already read-only in the
  live view today (`page-model.md` section 3). Collaboration does the same: NoteCraft does not
  write that page file from the document, keeps the file as it is, and says why. The page merges
  again once the markup is fixed in the code view.

**Ink files** record the collaboration version they were rendered from too, in a metadata
element of the SVG, so a copy of an ink file can be checked in the same way. An ink file without
that element is handled as in case 4.

**Conflict copies of rendered files.** If a sync tool keeps two copies of a page file or an ink
file (for example `index (1).html`), NoteCraft checks each copy as above. A copy that matches a
rendering of a version the merged document already contains is removed. A copy that holds a hand
edit is taken in as one and then removed. A copy that cannot be checked is kept, and
`notecraft-cli check` goes on reporting it.

### 7.7 Size and history

- A writer compacts its own device folder from time to time. It reads the folder's snapshot and
  chunk files, writes a new snapshot that contains all of them, and then deletes exactly the files
  it read, the older snapshot included, and nothing else. A chunk that another process created
  meanwhile is not in the list, so it stays. If two processes compact at once, both new snapshots
  hold every change, and the next compaction folds them into one. The folder therefore holds one
  snapshot plus recent chunks, not a growing list of snapshots (R8).
- History may be trimmed in a snapshot, but only below the oldest version that is still needed:
  the oldest version any device folder shows it has merged, and the oldest version recorded by
  the page file or an ink file. A recorded version can then still be checked out, and every device
  whose folder is visible can still merge.
- A device that is not yet visible, for example one that has been offline since before the trim,
  may have edits based on trimmed history. Loro cannot merge them, and they are never dropped.
  That device's folder holds its own history, so NoteCraft loads its document on its own and
  handles it as a second base (section 7.3): the work is kept as a sibling page, and the user
  decides what to copy across. Section 7.6 case 5 covers a version trimmed anyway, for
  example by an older copy of NoteCraft. The compaction rule (age, size or both) is set by the
  prototype.
- The collaboration folder counts toward the page's size limit, as the page file does today.

### 7.8 Protected sections

A locked section seals its pages' collaboration files with the page. Nothing in `collab/` stays
readable while the section is locked (R10).

A locked section is one sealed file (`folder-format.md` section 4.1). If two devices each unlock,
edit and lock the same section offline, both rewrite that file and the sync tool keeps two
copies. This RFC does not merge them: protected sections are an exception to automatic merging,
and the copies are handled as today. Merging them while keeping the content protected is for a
later RFC.

### 7.9 Page versions

`.notecraft/versions` keeps working as today. Using Loro's `checkout` for versions is a possible
later change, not part of this RFC.

### 7.10 Ids

Block and page ids must be unique across devices before Stage 2. The ULID change planned in
`folder-format.md` is a prerequisite.

### 7.11 Metadata

`_node.toml` and other key and value files follow section 5.4, outside the CRDT.

### 7.12 Live transport (later)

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
| 2 | Devices through a folder sync tool | Two machines edit one notebook offline and merge. Conflict copies of rendered files are removed as section 7.6 says; none hold lost work |
| 3 | Live transport | A separate RFC |

## 9. Prototype plan (Stage 0)

A crate under `poc/`, not part of the workspace, like the earlier notebook proof of concept.

1. Turn the block model into a Loro document and back. Round-trip every Welcome notebook page in
   both formats and compare the page files.
2. Simulate two devices on one shared folder: the same paragraph, different paragraphs, a moved
   block, a delete against an edit, a table cell, and ink strokes. Check that both sides converge
   and the written HTML and Markdown stay valid.
   - Start from one existing page on two devices that are offline, build the base on each,
     merge, and check that each original block appears once (section 7.3).
   - Deliver the chunk files before the page file, and the page file before the chunk files.
     Check that no text is lost or doubled in either order (section 7.6).
   - Run two processes on one device that save and compact at the same time, and check that no
     change is lost (section 7.7).
   - Make a sync conflict copy of the page file and of an ink file, one with a hand edit and one
     without, and check which copies are removed (section 7.6).
   - Start two offline devices from different page files, and check that the two bases are
     detected and the second device's work is kept as a sibling page (section 7.3).
   - Let two devices take in the same hand-edited file while each has merged different changes,
     and check that the edit appears once (section 7.6, case 3).
   - Reopen a page after two bases were split, and check that no second sibling page is made
     (section 7.3).
   - Trim history, then bring back a device whose edits are based on the trimmed part, and check
     that its work is kept as a sibling page (section 7.7).
   - Replace the page file of a page that has collaboration data with one that has no recorded
     version, and with one whose version was trimmed, and check that neither is overwritten
     (section 7.6, cases 4 and 5).
   - Insert a block on one device and justify a later block on another, and check that the right
     block is justified (section 7.6).
   - Compact repeatedly and check that one snapshot remains (section 7.7).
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
4. Whether a device that rejoins after a trim (section 7.7) should get more help than a sibling
   page, for example a block-by-block comparison.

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
