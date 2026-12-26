# Control protocol

Last reviewed: 2026-10-17.

A running NoteCraft window can be driven by scripts and tools over a loopback port. This is
how the UI tests, the headless screenshot runner and any later automation talk to the app. It
follows the control channel of the other Craft apps, so the same tools can drive them.

## Starting it

```bash
notecraft --control 0
```

`0` picks a free port. The window prints nothing; read the port and the key from the key file.
The channel is off unless `--control` is given. Each native child note window gets its own
port and key file when the parent uses the channel. Closing that child removes its key file.
See [Note windows](note-windows.md) for lifetime and conflict behavior.

## Security

- The listener binds `127.0.0.1` only.
- Every connection must present the window's key. The key is 256 random bits (64 hex
  characters), written to `control-key.local-PORT` next to the settings file, and removed when
  the window closes. On Unix the file is mode 0600. On Windows it relies on the user folder's
  permissions (assumed, not verified here).
- Keys are compared without early exit.
- A line is at most 1 MiB. A connection idle for 30 seconds is dropped; a client that waits longer
  between requests connects again, as `notecraft-cli mcp --connect` does. Junk, a wrong key or an
  over-long line gets one error reply and the connection closes.
- The window answers within 30 seconds or the caller gets an error.
- A window that is not drawn, because it is minimized for example, still answers `engine.commands`,
  `engine.execute`, `ui.inspect`, `ui.open` and `ui.dialog.close`. Every other method waits until
  the window is shown again, and so do the commands `window.new` and `window.quick-note`.
  Requests that change something keep their order: behind one that waits, only `engine.commands`
  and `ui.inspect` are still answered. A waiting `ui.screenshot` changes nothing and holds up no
  other request: it shows the window as it is when it is drawn again. A click, a key or a paste
  the window has not acted on yet holds up every request. After 30 seconds the caller gets the
  error above, but the request is not cancelled: it still runs once the window is shown.

## Wire format

JSON lines over TCP: one request object per line, one reply line per request.

```json
{"id": 1, "key": "<key>", "method": "ui.inspect", "params": {}}
```

The key is needed on the first request of a connection (or on a `method: "auth"` request, which
returns `{}`); later requests on the same connection may leave it out. Replies:

```json
{"id": 1, "ok": true, "result": {}}
{"id": 1, "ok": false, "error": "unknown method 'x'"}
```

## Methods

| Method | Params | Result |
|---|---|---|
| `auth` | none | `{}` |
| `engine.commands` | none | every command: `id`, `label`, `params`, `changesTree` |
| `engine.execute` | `command`, `params` (object) | the command's output; same as `notecraft-cli run` |
| `ui.inspect` | none | visible tree rows, open page, canvas `viewOffset` in screen points and `horizontalBar` and `horizontalThumb` (the page's sideways scroll bar and its thumb as `[left, top, right, bottom]` in screen points, or null when the page fits the view) (the caret: its block, text, `at` and `anchor` in characters; `containers`: the boxes the blocks are arranged in; `across`: a selection dragged across more than one block, as the block and byte at each end, or null; `selectedContainer`: the index of the box that is selected, or null; `edgesShown`: the boxes whose edges are showing, by index; `nav` (`back` and `forward` counts and the `current` page), `quickAccess` (which of Back, Forward, Undo and Redo are shown, `below`, `hidden`); `windowFrame` (`own` when the band across the top is the title bar, `system` when the system draws it); and `history`: how many steps of undo the page is keeping, where in them it is, and whether undo and redo have anywhere to go), theme, `pagePrefs` (File > Options: `centrePage`, `fitDateBox`, `outlineNewBoxes`), `window` (its size as `width`, `height` and `pixelsPerPoint`, and `secondary` and `conflict` for [note windows](note-windows.md)), `pageDiagrams` (the same counts for the Mermaid diagrams of the page as it is drawn, `found`, `drawn`, `drawing`, `failed`), `panes` (whether the side panel is split into organisers and pages, and whether the organisers column is showing), `tagsSummary` (while Home > Find Tags is open: its `scope`, `page`, `section`, `notebook` or `all`, whether it shows only `unchecked` To Do items, and the `lines` it lists, each with its `tag`, `text`, `done` (for a To Do), `page` and `section`; null while it is closed), `paper` (the rule lines behind the pages, by id), `proofing` (Review's spelling and thesaurus: the `language` checked in, the one `chosen` (empty for Automatic), `status` (`native`, `dictionary`, `no-dictionary`, `not-checked` or `not-loaded`), `spelling` while its pane is open (the `words` spelt wrong, each with its `word`, `block`, `cell`, `start` and `end` in characters, the `current` one, and `otherScript`, how many words in another script were passed over), and `thesaurus` while it is open (the `query`, the `place` of the word on the page, its `meanings` each with `part` and `words`, and `missing` when there is no thesaurus for the language)), `linkedNotes` (Review > Linked Notes: whether its pane is `open`, the source it is `running` with (`kind`, `target`, `title`) or null, and the page's linked `paragraphs`, each with its `block`, `source` and `kind`), `sectionLocks` (the password-protected `sections` in the open notebooks, each with its `title` and whether it is `locked`, how many this window holds unlocked, `unlockedHere`, and the password being `asking` for, with its `ask` (`Protect`, `Change`, `Remove` or `LockLeftOpen`) and `problem`, or null), `liveCaptions` (View > Live Captions: whether the bar is `open`, whether the microphone is `listening` (`off`, `starting`, `on` or `stopping`), how many stretches are `finishing`, the captions `text`, the `device` and `language` chosen and the `problem` that stopped it, null only on web and Android builds; on desktop it is an object even with the bar closed or no caption text), `customGroups` (the person's own ribbon groups, each with its `name`, `tab`, whether it is `shown` and its `commands` by id), `spokenSearch` (whether audio search is `on`, the `clips` found for the query, each with its `title`, `recording`, `start`, `block` and `text`, and the `unindexed` recordings with no timed transcript), `screenClip` (Insert > Screen Clipping: whether one is `active`, and while it is, the capture command as the `tool` line, whether the tool is `running`, whether it is `watchingClipboard` for the tool's picture, and whether the window was `hidden` for it), `recording`, `start`, `block` and `text`, and the `unindexed` recordings with no timed transcript), `recording` (Insert > Record Audio and Record Video: the `recording` in progress, with its `media` (`audio` or `video`), `link`, whether it is `listening`, `paused` or `saving`, its `seconds` and `problem`, or null; and the `playback` bar's recording, with its `name`, whether it is `playing`, and its `position` and `duration` in seconds, or null), `pass` (how many frames the window has drawn: read twice, it says whether an idle window keeps drawing), `ink` (among the rest, each stroke's colour in `strokeColours` and thickness in points in `strokeWidths`, in order) and `pen` (see below) |
| `ui.window.reload` | none | `{reloaded: bool}`; explicitly discard local changes and reload the page |
| `ui.window.keep-copy` | none | `{path: string}`; keep local text and ink as a new sibling page |
| `ui.dialog.close` | none | `{closed: string or null}`: closes the open dialog as its close button or Cancel would, and names it (`first-use-wizard`, `delete`, `alert` and so on), or null when none was open. The Welcome wizard a first start shows covers the window and takes its clicks and keys; closing it skips setup and marks it seen, as its × does. `ui.inspect` names the open dialog in `dialog`. |
| `ui.open` | `path` (relative to the notebooks folder) | the same as `ui.inspect`, or an error |
| `ui.expandAll`, `ui.collapseAll` | none | `{}` |
| `ui.back`, `ui.forward` | none | `{}`; the page before or after in the pages opened, skipping any that are gone |
| `ui.undo`, `ui.redo` | none | `{}`; the page's words and boxes, or the last stroke if the pen came last |
| `ui.theme` | `mode` (`light`, `dark`, `system`), `accent` | `{theme, modePref}` |
| `ui.click` | `x`, `y`, `button`, `count`, `alt`, `ctrl`, `shift` | `{}` (events are queued one per frame) |
| `ui.move`, `ui.press`, `ui.release` | `x`, `y`, `button` | `{}` |
| `ui.key` | `key` (an egui key name), modifiers | `{}` |
| `ui.text` | `text` | `{}` (typed into the focused widget) |
| `ui.paste` | `text` | `{}` (pasted, so a tab-separated table becomes a table) |
| `ui.scroll` | `y` (required), `x`, `shift` | `{}` (scrolls the canvas; negative `y` moves down it, and `shift: true` maps vertical wheel movement to horizontal canvas movement) |
| `ui.resize` | `width`, `height` | `{}` |
| `ui.screenshot` | `path` (optional) | the PNG saved to `path`, or returned as base64 |
| `app.quit` | none | `{}` (saves first) |

Coordinates are in points, not pixels. Middle-button drag pans the canvas in both directions.
Ordinary wheel movement scrolls vertically; Shift+wheel scrolls horizontally. When the page's content reaches past the sides of the view, a scroll bar along the bottom of the page moves the canvas sideways too; it stops at the ends of the content. `engine.execute`
saves the open page before it runs, so a command sees what the user sees. The `export.*`
commands are an exception: preparing, writing or cancelling an export never saves the source.
`export.prepare` includes the open editor's unsaved text and changed ink when it is inside
the requested scope, unless an explicit editor snapshot is supplied. Paths in replies from
the headless runner are redacted.

### What `pen` reports

`{"seen": false, "pressure": 1.0, "hardest": 0.0, "readings": 0}` until a device reports a
pressure to this window; after that, `seen` is true and the three numbers are the pressure
now, the hardest press so far and how many readings have arrived. A mouse always reads 1.0
with `seen` false.

Nothing draws with this yet. It is here so the question "does a pen reach NoteCraft on this
machine" can be answered without a person in front of the window. On Windows the pressure is
real: measured on 2026-10-18 at a hardest press of 0.930 over 1223 readings (winit reads
`WM_POINTER`). On macOS, Linux and Wayland winit drops the tablet fields, so a pen there
reports nothing. Tilt and the eraser end are not available on any platform.
`crates\ui-egui\src\stylus.rs` has the detail, and
`cargo run -p notecraft --example pen_check` opens a sheet to scribble on.

## Headless use

`ui_shot` runs the same methods against a window drawn off screen, so no real window opens:

```bash
cargo run -p notecraft-ui-egui --example ui_shot -- script.jsonl
```

A script is JSON lines. Control requests are sent as they are. Extra lines: `{"shot": "/abs/out.png"}`,
`{"steps": n}`, `{"wait": ms}`, and options (`width`, `height`, `scale`, `empty`, `theme`,
`notebook`) before the first other line. `notebook` names a notebook folder to copy into the
window's temporary notebooks folder, for example `docs/demo/DemoNotebook`; the original is not
touched. The README pictures are made this way: `scripts/readme-screens.jsonl` and
`cargo xtask screenshots`.

## Tests

`control.rs` tests the transport with a stand-in window: key required, key file lifetime, junk,
over-long line, busy port. `tests/ui.rs` drives the real window in process and over a real TCP
connection.
