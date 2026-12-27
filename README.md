<p align="center">
  <b>English</b> · <a href="README.es.md">Español</a> · <a href="README.zh.md">中文</a> · <a href="README.ru.md">Русский</a> · <a href="README.ja.md">日本語</a> · <a href="README.fr.md">Français</a> · <a href="README.de.md">Deutsch</a> · <a href="README.ar.md">العربية</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.ko.md">한국어</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.fa.md">فارسی</a> · <a href="README.he.md">עברית</a> · <a href="README.ur.md">اردو</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/AlienTechSoftware/notecraft-assets/79f89d2d05db157e769abed00b8fdba1b92828b3/shared/brand/notecraft-social-dark.png">
    <img alt="NoteCraft. A clean-room OneNote recreation for local files and sync on your terms." src="https://raw.githubusercontent.com/AlienTechSoftware/notecraft-assets/79f89d2d05db157e769abed00b8fdba1b92828b3/shared/brand/notecraft-social-light.png" width="100%">
  </picture>
</p>

<p align="center">
  <sub>Join our community on <a href="https://discord.gg/KZfCj8SDr">NoteCraft Discord</a>. NoteCraft is an independent, third-party open-source project. It is not affiliated with, endorsed by or sponsored by ArtCraft, <a href="https://getartcraft.com/">getartcraft.com</a> or its <a href="https://discord.com/invite/artcraft">ArtCraft Discord</a>.</sub>
</p>

<p align="center">
  <b>A clean-room OneNote recreation for local files and sync on your terms.</b>
</p>

<p align="center">
  NoteCraft is an open-source, clean-room recreation of the OneNote notebook experience. It keeps notebooks, sections, pages, pictures and attachments as ordinary folders and files on your device. You can choose how to sync and back them up, using tools you already trust, without a NoteCraft server or account.
</p>

<p align="center">
  <a href="https://notecraft.cloud/"><img src="https://raw.githubusercontent.com/AlienTechSoftware/notecraft-assets/79f89d2d05db157e769abed00b8fdba1b92828b3/shared/brand/try-notecraft-badge.png" alt="Try NoteCraft!" height="40"></a>
  <br>
</p>

<p align="center">
  <a href="https://github.com/AlienTechSoftware/notecraft/actions/workflows/ci.yml"><img alt="CI status on main" src="https://github.com/AlienTechSoftware/notecraft/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <a href="https://github.com/AlienTechSoftware/notecraft/releases/latest"><img alt="Latest release, read from GitHub" src="https://img.shields.io/github/v/release/AlienTechSoftware/notecraft?style=flat-square&color=3b5bdb&label=latest%20release"></a>
  <a href="docs/coverage.json"><img alt="Line coverage on Windows, from docs/coverage.json" src="https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fraw.githubusercontent.com%2FAlienTechSoftware%2Fnotecraft%2Fmain%2Fdocs%2Fcoverage.json&query=%24.badges.windows&label=coverage%20%C2%B7%20windows&color=2f9e44&style=flat-square&cb=2"></a>
  <a href="docs/coverage.json"><img alt="Line coverage on Linux, from docs/coverage.json" src="https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fraw.githubusercontent.com%2FAlienTechSoftware%2Fnotecraft%2Fmain%2Fdocs%2Fcoverage.json&query=%24.badges.linux&label=coverage%20%C2%B7%20linux&color=2f9e44&style=flat-square&cb=2"></a>
  <img alt="Written in Rust" src="https://img.shields.io/badge/written%20in-Rust-2b47b5?style=flat-square&logo=rust&logoColor=white">
  <img alt="Runs on Windows, macOS, Linux, FreeBSD and Android" src="https://img.shields.io/badge/runs%20on-Windows%20%C2%B7%20macOS%20%C2%B7%20Linux%20%C2%B7%20FreeBSD%20%C2%B7%20Android-3b5bdb?style=flat-square">
  <img alt="Licensed MIT or Apache-2.0, at your option" src="https://img.shields.io/badge/licence-MIT%20OR%20Apache--2.0-3b5bdb?style=flat-square">
  <img alt="Drivable from a command line, a control channel and an MCP server" src="https://img.shields.io/badge/agents-CLI%20%C2%B7%20control%20channel%20%C2%B7%20MCP-3b5bdb?style=flat-square">
</p>

<p align="center">
  <img src="docs/images/hero.png" alt="NoteCraft with a purple title band across the top, holding the Quick Access Toolbar, the page title and the tab names, and the Home tab of the ribbon open. On the left a tree shows two notebooks, a blue My Notebook with an orange Work section group and a teal Ideas section. The selected page Format ideas leads with its title, followed by a checklist with ticked boxes, a numbered list, a quote, a table and an equation. Its format and save state appear in the status bar." width="100%">
  <br><sub><b>The sample notebooks.</b> The ribbon, coloured notebooks and sections, and a page written in the type it will be read in.</sub>
</p>

<p align="center">
  <a href="#a-tour">A tour</a> ·
  <a href="#why-notecraft">Why NoteCraft</a> ·
  <a href="#what-works-today">What works today</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="#downloads">Downloads</a> ·
  <a href="#how-your-notes-are-stored">How your notes are stored</a> ·
  <a href="docs/how-to">How to</a> ·
  <a href="#for-agents-and-scripts">For agents and scripts</a> ·
  <a href="#architecture">Architecture</a> ·
  <a href="#how-it-is-tested">How it is tested</a> ·
  <a href="#status-and-what-is-missing">Status</a> ·
  <a href="#credits-and-licence">Credits and licence</a>
</p>

## A tour

Local dictation is included in the Linux, Windows and macOS packages, which carry a whisper-cli
and model. Build it from source with `cargo build -p notecraft --features voice` and choose your
own; review the transcript, then Insert with normal Undo and autosave. See
[dictation setup and limits](docs/how-to/dictate.md). A plain source build without the
`voice` feature has no microphone support. Hardware/model and Windows/macOS voice
acceptance remain unverified.

Every picture below is NoteCraft itself, drawn off screen by its own test harness
(`cargo xtask screenshots`), not a mock-up.

<table>
<tr>
<td width="50%" valign="top"><img src="docs/images/ribbon-home.png" alt="The Home tab of the ribbon in Brazilian Portuguese, with groups for Clipboard, Basic Text, Styles, Tags, Email and Meetings; the Styles box previews Título 1 and Título 2" width="100%"><p align="center"><sub><b>Home, in Brazilian Portuguese.</b> The interface follows the selected language, including the style gallery.</sub></p></td>
<td width="50%" valign="top"><img src="docs/images/tags.png" alt="A page called Trip with two to-do boxes, one ticked, and five tagged lines: a star for Important, a question mark, a light bulb for Idea, a telephone and a globe" width="100%"><p align="center"><sub><b>Tags.</b> To Do, Important, Question, Idea and the rest, written into the page as plain text and drawn as the marks you already know.</sub></p></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/images/equations.png" alt="A page of equations: an inline fraction and square root flowing with the text, and two display equations, the quadratic formula and a sum with an integral, drawn in a tinted box" width="100%"><p align="center"><sub><b>Equations.</b> A TeX subset drawn natively: fractions, roots, sums, integrals and scaled brackets.</sub></p></td>
<td width="50%" valign="top"><img src="docs/images/dark-default.png" alt="The same window in the default dark theme: dark surfaces, light text and purple accents" width="100%"><p align="center"><sub><b>12 themes.</b> Light and dark, six accents each, every colour checked for contrast by a test.</sub></p></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/images/file-screen.png" alt="The File screen listing two notebooks with their coloured covers, the folder each one lives in, an Open folder button and a note that online notebooks are not built" width="100%"><p align="center"><sub><b>File.</b> Your notebooks and where they live on disk. Anything not built says so instead of hiding.</sub></p></td>
<td width="50%" valign="top"><img src="docs/images/html-page.png" alt="An HTML page shown as it reads: a heading, bold and italic text, a link, a bulleted list, a to-do line, a table, a quote, an inline equation and a Mermaid diagram drawn as connected boxes. The navigation shows nested sub-pages." width="100%"><p align="center"><sub><b>Both formats.</b> A page is HTML or CommonMark; the same editor, the same look, the file stays in its own format.</sub></p></td>
</tr>
<tr>
<td colspan="2" valign="top"><img src="docs/images/ribbon-insert.png" alt="The Insert tab of the ribbon with groups for Insert Space, Tables, Files, Images, Media, Links, Recording, Time Stamp, Pages and Symbols" width="100%"><p align="center"><sub><b>Insert.</b> Tables and spreadsheets, files and printouts, pictures and screen clippings, recordings, date stamps, page templates, equations and symbols.</sub></p></td>
</tr>
<tr>
<td colspan="2" valign="top"><img src="docs/images/page-source.png" alt="The page source view: a list of the page's files on the left, index.md and assets/koala.png, and on the right the whole page file as text, its head with the id, title, order and dates above its Markdown body" width="100%"><p align="center"><sub><b>Inside a page.</b> The files a page owns, and what is in each: the whole page file, head and body, to read and to edit.</sub></p></td>
</tr>
<tr>
<td colspan="2" valign="top"><img src="docs/images/diagrams.png" alt="A page with two Mermaid diagrams drawn where they stand: a pie chart of pages by format, and a bar and line chart of pages per month, in the theme's colours" width="100%"><p align="center"><sub><b>Diagrams and charts.</b> Mermaid source in the page, drawn where it stands; click one to edit it: flowcharts, sequence, pie, bar and line, and more.</sub></p></td>
</tr>
</table>

## Why NoteCraft

- **Your notes are files.** A notebook is a folder. A page is `index.html` or `index.md` with its
  pictures beside it. Open them in any editor, grep them, put them in git, or delete the app.
- **You can look inside.** A OneNote section is one binary file, and a text editor shows noise.
  NoteCraft's page source view lists every file a page owns and shows what is in each, the page's
  own text with its head, the drawing, the pictures, so you can check what your notes contain
  without taking anyone's word for it. See [Look inside a page](docs/how-to/look-inside-a-page.md).
- **Sync is your sync.** Put a notebook in the folder OneDrive, Google Drive, Dropbox, kDrive,
  Nextcloud, ownCloud, Syncthing or iCloud already watches. On Windows, macOS and Linux,
  File > New and File > Open find the OneDrive, Google Drive, Dropbox, kDrive, Nextcloud,
  ownCloud and iCloud folders for you. A folder that is not found, such as Syncthing's or one a
  sync app keeps on Android, is opened with Browse. There is no NoteCraft server and no account.
- **No depth limit.** Note taking apps usually cap sub-pages at a level or three, because their
  file format says so. Here a page is a folder, so pages nest as deep as you like.
- **Familiar.** The Office-style ribbon, the File screen, coloured notebooks and sections, tags,
  to-do boxes, a page you write on directly. Nothing new to learn.
- **Fast and small.** One Rust binary on the GPU through [egui](https://github.com/emilk/egui).
  No Electron, no browser engine, no database.
- **Scriptable.** Every action is a command with an id, shared by the window, a command line, a
  loopback control channel and an MCP server, so an assistant can use your notes without a
  cloud account.
- **Honest.** Everything unfinished is written down in [docs/gaps.md](docs/gaps.md) and
  [ROADMAP.md](ROADMAP.md). The app says "not built" where it means it.

## What works today

| Area | What you get |
|---|---|
| **Structure** | Notebooks, section groups, sections and pages as folders; sub-pages to any depth; expand and collapse at every level; a new notebook starts with a section and a page, the way you expect |
| **Writing** | Write straight on the page in its finished look: headings, bold, italic, links, quotes, lists. Enter splits the line at the caret, Tab indents a list item, Backspace joins lines |
| **Two formats** | HTML (the default) and CommonMark + GFM, chosen per page, per section, per notebook or globally; the file keeps its own format when you edit it |
| **Containers** | A page is a sheet of boxes, not one column: move a box by the bar on top, resize it by the right edge; select one whole to cut, copy or delete it; each box is an element in the page's own text |
| **Page source** | The `< >` button opens the page's folder: every file the page owns on the left, the one you pick on the right. The page file shows its head (id, title, dates) above its body, which you can edit; a drawing's SVG shows as text, pictures as pictures, and a file nothing on the page uses is marked |
| **Right to left** | Arabic, Hebrew and the rest draw, with a direction for the page, the line or the run, kept in the text itself so it travels. Mixed lines are not reordered yet |
| **Tags** | To Do, Important, Question, Remember, Definition, Highlight, Contact, Address, Phone, Web site, Idea, Critical: stored as plain text in the page, drawn as the marks you know |
| **Diagrams and charts** | Mermaid diagrams, in a fenced block (Markdown) or `<pre class="mermaid">` (HTML), drawn in the page where they stand: flowcharts, sequence, class, state, ER, Gantt, mind maps, pie, bar and line charts. Click one to edit its source. A diagram that cannot be drawn says why and stays as text |
| **Equations** | KaTeX-style TeX maths drawn natively in real maths fonts, inline and display: fractions, roots, sums, integrals, matrices, cases, accents, with a gallery to start from |
| **Pictures and files** | Drop a file on the page: copy it into the page's folder or link to it where it is, and it asks which |
| **Colours** | Nine colours for notebooks, section groups and sections, saved in the folder |
| **Themes** | 12 themes, light and dark in six accents, with contrast guaranteed by a test; a sun or moon switcher |
| **Finding things** | Search across every page of every notebook, with snippets |
| **Ribbon** | Home, Insert, Draw, History, Review and View, with Table and Source tabs that appear when they apply; a File screen for whole notebooks. Ctrl+F1 or a double-click on a tab folds it to its tab names |
| **Drawing** | Pens, fountain pens, pencils and highlighters with pressure, erasers, Select and Lasso Select to move, stretch, turn and restyle ink, ten regular shapes, a ruler, Automatic Shapes, and Ink to Text and Ink to Shape |
| **Review and History** | Spelling and a thesaurus, password-protected sections, page versions, recent edits, find by author and a recycle bin for pages and sections |
| **Recording** | Audio and video recordings on the page, and local dictation that never leaves the computer |
| **Windows** | A second note window (Ctrl+M) and Quick Notes (Ctrl+Shift+M), each with its own navigation, and each exposed to accessibility tools such as Windows UI Automation |
| **Languages** | The interface in 22 languages, including Arabic, Hebrew, Persian and Urdu written right to left; the Welcome notebook in 16 |
| **Safety** | Autosave through a temporary file and a rename; a checker for the folder rules; every command tested against junk parameters |
| **Agents** | An MCP server on stdin and stdout: the tree, search, reading and writing pages, making notebooks, running any command; with the window open it can also see what you see, take a screenshot and close a dialog such as the first-start Welcome wizard |
| **Import** | Import notebook folder and Import file in the window, or `notecraft-cli import onenote`, turns `.one` section files and `.onepkg` packages, the ones the Office note taking app writes, into notebooks, sections, pages and sub-pages in either page format, with pictures, attachments, handwriting, drawings and tags. Password protected sections are not read yet. Import Obsidian vault in the window, or `notecraft-cli import obsidian`, brings in an Obsidian vault, with links between pages, pictures and attached files |

The honest picture is in [docs/feature-parity.md](docs/feature-parity.md) (feature by feature
against the app most people are moving from) and [docs/gaps.md](docs/gaps.md) (what is missing
or unproven).

## Quick start

You need [Rust](https://rustup.rs).

```sh
cargo run --release -p notecraft                      # the app, on ~/Documents/NoteCraft
cargo run --release -p notecraft -- --notebooks ./my-notebooks
```

Try it on sample notebooks without touching your own:

```sh
cargo run -p notecraft-cli -- --notebooks ./demo sample
cargo run --release -p notecraft -- --notebooks ./demo --expand-all
```

To try the Welcome demo notebook from its generated release files, first copy one format into the ignored `./my-notebooks`
folder. The copy task never writes to `docs/demo/DemoNotebook`:

```sh
cargo xtask demo-copy html
cargo run -p notecraft -- --notebooks ./my-notebooks --expand-all
```

Use `cargo xtask demo-copy cmgfm` for the CMGFM version. `cargo xtask demo` rebuilds the official
demo and then replaces the HTML scratch copy with it, so any edits made to that copy are lost. To
replace the copy on purpose without rebuilding, use `cargo xtask demo-copy html --replace`; this
also discards edits made to that copy.

## How your notes are stored

```text
Notes/                        the notebooks folder
  my-notebook/                notebook          _node.toml
    work/                     section group     _node.toml
      projects/               section           _node.toml
        project-x/            page              index.html + assets/
          index.html
          assets/diagram.png
          meeting-notes/      sub-page          index.md + assets/
    ideas/                    section           _node.toml (format = "cmgfm")
      format-ideas/
        index.md
```

A page carries its own metadata (title, id, order, created, updated) in front matter or in
`<meta>` tags, so a page is still a page after it is copied, moved or synced. The rules, down to
name length and conflict copies, are in [docs/folder-format.md](docs/folder-format.md).

## For agents and scripts

Every user-visible action is a command with an id, and every front end dispatches the same ones:

```sh
notecraft-cli commands                                  # every command and its parameters
notecraft-cli run notebook.create name=Work
notecraft-cli run node.create parent=work kind=page title="First page"
notecraft-cli tree
notecraft-cli search "quarterly"
notecraft-cli check work
```

The running window can be driven over a loopback port, which is how the screenshots above are
made and how the UI tests work:

```sh
notecraft --control 0        # prints nothing; the port and key are in control-key.local-PORT
```

It speaks JSON lines: `engine.execute`, `ui.open`, `ui.caret`, `ui.click`, `ui.key`, `ui.text`,
`ui.theme`, `ui.screenshot`, `ui.inspect`, `ui.dialog.close`. A window started with a new
settings file opens on the Welcome wizard; `ui.dialog.close` closes it before a script goes on. See [docs/control-protocol.md](docs/control-protocol.md)
and the command list in [docs/commands.md](docs/commands.md), which a test keeps in step with the
code.

An assistant reaches the same commands over the **Model Context Protocol**, on stdin and stdout:

```sh
notecraft-cli mcp                  # the notebooks folder, nothing running
notecraft-cli mcp --connect 54321  # a running window, so it sees what you see
```

Tools for the tree, search, reading and writing pages, making notebooks and nodes, checking a
notebook, and running any command by id, and with a window, inspecting it, closing its dialog and
taking a screenshot; resources for the tree, the commands and any page.
Deleting is not a tool of its own. It is stdio only: no network, no account, nothing uploaded.
See [docs/mcp.md](docs/mcp.md).

## Architecture

A Cargo workspace in layers. `cargo xtask layers` enforces that a crate only depends on lower
layers, and that nothing below the UI layer knows about egui.

| Layer | Crate | Job |
|---|---|---|
| L0 | `notecraft-model` | Node kinds, page formats, tags, name rules, ids, time |
| L0 | `craft-update` | Release checking and self-updating, shared with the other Craft apps |
| L1 | `notecraft-formats` | HTML and CommonMark: front matter, parsing into blocks, writing blocks back |
| L1 | `notecraft-math` | TeX maths typeset into drawing items (RaTeX, with a small engine of its own as the fallback) |
| L1 | `notecraft-diagram` | Mermaid source found in a page, drawn as a picture |
| L1 | `notecraft-ink` | Pen strokes, their shape on the page, and the SVG they are stored in |
| L1 | `notecraft-text` | parley for the runs of a line, their order and direction |
| L1 | `notecraft-search` | A tokenizer and a BM25 index for search |
| L1 | `notecraft-proofing` | Spelling and the thesaurus |
| L1 | `notecraft-ocr` | Printed text read from pictures |
| L1 | `notecraft-onenote` | Reads `.one` section files: the revision store and its objects |
| L1 | `notecraft-input-language` | The active keyboard language, for the direction at the caret |
| L1, L3 | `craft-voice-core`, `craft-voice-runtime` | Local dictation: sessions, capture and transcription |
| L2 | `notecraft-store` | Notebooks as folders: the tree, pages, attachments, settings, search, the checker |
| L3 | `notecraft-import` | A folder of `.one` files turned into a notebook tree |
| L4 | `notecraft-engine` | The session and the command registry |
| L5 | `notecraft-mcp` | The command registry as an MCP server |
| L6 | `notecraft-ui-egui` | The window: tree, ribbon, the page and how it is written on, themes |
| apps | `notecraft`, `notecraft-cli`, `notecraft-setup`, `notecraft-web`, `notecraft-android` | The desktop window, the command line, the first-run setup helper, the browser demo and the Android app |
| tools | `xtask` | `cargo xtask ci` and friends |

More in [docs/architecture.md](docs/architecture.md). Guides for using it are in
[docs/how-to](docs/how-to): starting a notebook, writing a page, tagging a line, adding
pictures, syncing, choosing the page format, making it yours, scripting it, and moving your
notes in with the importer.

## How it is tested

```sh
cargo xtask ci     # fmt, clippy -D warnings, every test, layers, assets, links, text style
```

About 2,950 tests. The interesting ones:

- **Paired pixel tests.** Every icon is drawn by the app and by an independent reference in the
  same run and compared pixel for pixel, with negative controls that must fail. No golden images
  are committed, so nothing has to be regenerated on another machine.
- **A real window, driven headlessly.** The UI tests open the window off screen, click, type and
  read the page back through the control channel.
- **Contrast.** Every text and accent colour in all 12 themes is checked against its background.
- **Hostile input.** Every command runs with empty, huge, traversal and absolute-path parameters;
  the Markdown, HTML, TeX and `.one` readers are run on junk. Nothing may panic.
- **Round trips.** What the block writer writes, the parser reads back the same, for both page
  formats, so editing a page cannot quietly change it.
- **The MCP server over a pipe.** A whole conversation, from `initialize` to a notebook made,
  written, searched and checked, runs through the same stdio loop a client would use.

[docs/testing.md](docs/testing.md) explains the method, which follows the sibling Craft apps.

## Downloads

The [latest release](https://github.com/AlienTechSoftware/notecraft/releases/latest) lists the
builds below, and [all releases](https://github.com/AlienTechSoftware/notecraft/releases) keeps
the earlier versions and their notes. `<ver>` in a file name is the version number, and
`SHA256SUMS.txt` lists a checksum for every file.

| Build | Installer | Portable |
|---|---|---|
| Windows x64 (64-bit Intel and AMD) | `notecraft-<ver>-windows-x64.msi` | `notecraft-<ver>-windows-x64-portable.zip` |
| macOS (Apple Silicon and Intel) | `NoteCraft-<ver>-macos-aarch64.dmg`, `NoteCraft-<ver>-macos-x86_64.dmg` | `NoteCraft-cli-<ver>-macos-aarch64.zip`, `NoteCraft-cli-<ver>-macos-x86_64.zip` (command line) |
| Linux x64 and ARM64 (glibc 2.35 or later: Ubuntu 22.04, Debian 12, Raspberry Pi OS Bookworm or newer) | `.deb`, `.rpm`, `.pkg.tar.zst`, `.flatpak`, `.AppImage` | `notecraft-<ver>-linux-x86_64.tar.gz`, `notecraft-<ver>-linux-aarch64.tar.gz` |
| FreeBSD x86_64 (FreeBSD 15.1 or later, 64-bit Intel and AMD) | - | `notecraft-<ver>-freebsd-x86_64.tar.gz` |
| Android (64-bit ARM, Android 8 or later) | `notecraft-<ver>-android-arm64.apk` | - |

![Tested on FreeBSD, NoteCraft 0.0.25](docs/images/freebsd-0.0.25.png)
*Tested on FreeBSD, NoteCraft 0.0.25*

The browser demo is `notecraft-web-<ver>.zip`, the same build [notecraft.cloud](https://notecraft.cloud/) runs.
The site is moving to [notecraft-website](https://github.com/AlienTechSoftware/notecraft-website)
(see [docs/website.md](docs/website.md)).

**The desktop builds are not code-signed yet.** Windows SmartScreen may show "Windows protected
your PC": choose More info, then Run anyway. Smart App Control, where it is on, blocks the app
outright (issue #905). macOS may say the app is from an unidentified developer: right-click it and
choose Open. With the project's Android release key, updates install in place. If that key is unavailable,
a nightly uses a throwaway key and cannot update an APK signed by a different key. Back up your
notebooks before uninstalling. When release checksum signing is configured, `SHA256SUMS.txt.asc`
and `notecraft-linux-signing.public.asc` are published with the checksums. Check the download against `SHA256SUMS.txt`, and for a release
built on GitHub, against its build attestation:
`gh attestation verify <file> --repo AlienTechSoftware/notecraft`.

The MSI puts the program in Program Files and needs administrator rights. Its separate setup helper
places the optional demo notebook in the normal notebooks folder (Documents by default) on first
launch; the app itself only
opens notebook folders. In the portable zip, run `notecraft-setup.exe` for the same setup flow or
run `notecraft.exe` to start without setup. User notebooks remain plain folders, and uninstall
leaves them in place.

For the Linux tar archive, extract it and run `usr/bin/notecraft` (the app) or `usr/bin/notecraft-cli`
(the command line) from the extracted package. The archive does not include a setup helper.

On FreeBSD 15.1 or later, extract the archive into `/usr/local` from a root shell. Use the
filename you downloaded; for example:

```sh
tar -xzf notecraft-0.0.25-freebsd-x86_64.tar.gz --strip-components 1 -C /usr/local
```

The FreeBSD 14.5 loader cannot start this build because it lacks the required `setgroups`
symbol version.

The Android APK is new. Each release attempts an Android 15 emulator smoke check
(`android/smoke.sh`). People also run it on phones and tablets, where the keyboard and the pen
still have known problems (issues #727, #672 and #845); [android/README.md](android/README.md)
says how it works and [docs/gaps.md](docs/gaps.md) what it cannot do yet. Allow installs from your
browser or file manager to install it. Its notebooks live in the app's own storage, which Android
removes with the app. On a phone the window shows the notebooks or the page, one at a time.

Every release is an alpha. Nightly releases are marked latest on GitHub. [docs/releasing.md](docs/releasing.md) describes the
version numbers and how a release is built.

## Logs

The desktop app writes `notecraft.log` next to its settings: `%APPDATA%\NoteCraft\` on Windows. A
start from the Start menu has no terminal, so this file is what to attach to a bug report. It
records the start (version, folders), the window opening and closing, warnings and errors from the
graphics and window libraries, and any panic with its backtrace. Page text is not logged on
purpose, but a panic message can quote what the code was handling, so look before you share it. A log
over 1 MB moves to `notecraft.log.old`. `notecraft --version` and `notecraft-cli --version` print
the version and write no file.

## Status and what is missing

NoteCraft is **alpha**, version 0.0.33. It is not a ready product: it runs and it is tested, but
it is not finished, it has had little use, and a notebook you care about should have a backup. The
folder format can still change before 0.1. The other Craft apps describe themselves the same way.
What is missing:

- Built for **Windows, macOS, Linux, FreeBSD and Android**, and used most on Windows and Linux.
  macOS and Android get less testing, and none of the builds is signed with a trusted certificate.
- **Right-to-left text is most of the way there.** Arabic, Hebrew, Persian and Urdu draw, the
  interface reads in reading order, and a page, a line or a run can be given a direction. The
  window is not mirrored, and mixed-direction lines still have limits. Measured, not assumed;
  the stages are in the roadmap.
- The caret belongs to egui. **A selection can span blocks**, but typing over it is not built yet.
- **Import** does not read password protected sections or page dates, and a section with
  pictures, files or ink loses its tags.
- **Mermaid diagrams** are drawn in the page, and a click opens the source. They are drawn with a young renderer that is pinned to one version, and a very large one is refused.
- The koala artwork was generated by the owner with a licensed Windows Copilot (the owner's
  statement); it is not covered by the licence below. See [ATTRIBUTION.md](ATTRIBUTION.md).

**Versions.** The version on `main` is 0.0.33. A nightly release takes the next patch number each day it has new work, so check [Releases](https://github.com/AlienTechSoftware/notecraft/releases) for the newest build; any other change needs the owner's approval. NoteCraft follows the versioning of the Craft apps: `MAJOR.MINOR.PATCH`, still 0.x, tags like `v0.1.0`, and a hyphen such as `0.2.0-rc.1` for a pre-release. A minor release adds features, and a patch release only fixes bugs or rebuilds. We took this from the Craft apps' public tags and release guides, not from a written rule of theirs. Nightly releases are regular GitHub releases marked latest. See [docs/releasing.md](docs/releasing.md).

[ROADMAP.md](ROADMAP.md) has the order of work; [docs/gaps.md](docs/gaps.md) is the full list.

## Sponsors

<a href="https://github.com/sponsors/AlienTechSoftware"><img src="https://raw.githubusercontent.com/AlienTechSoftware/notecraft-assets/79f89d2d05db157e769abed00b8fdba1b92828b3/shared/brand/sponsor-button.svg" alt="Sponsor" height="32"></a>

[![GitHub Sponsors](https://img.shields.io/github/sponsors/AlienTechSoftware)](https://github.com/sponsors/AlienTechSoftware)

NoteCraft is funded by AlienTech Software.

<a href="https://alientech.software/"><img src="https://alientech.software/assets/alientech-software-badge.png" alt="AlienTech Software" height="40"></a>

## Mentions

NoteCraft is listed on [I Did My Own](https://idmo.app/p/notecraft) as an open-source OneNote alternative.

[![I did my own OneNote](https://idmo.app/badge/notecraft)](https://idmo.app/p/notecraft)

## Credits and licence

Interested in contributing? Start with the [contributor guide](CONTRIBUTING.md), then see
[`AGENTS.md`](AGENTS.md) for project skills and [`README_DEV.md`](README_DEV.md) for the developer workflow.

NoteCraft is a clean-room project. The `.one` reader is built from Microsoft's published
specifications ([MS-ONESTORE] and [MS-ONE]) and from using the app that writes those files,
never from its code or its assets. The notes behind the format work are in [docs/research](docs/research).

The icons in the window are drawn in code; there are no icon files. The fonts are the ones
[egui](https://github.com/emilk/egui) bundles. Everything in `assets/` and `docs/images/` has a
row in [ATTRIBUTION.md](ATTRIBUTION.md) saying where it came from, and a check fails the build if
one is missing.

NoteCraft is dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your
option, the same as the sibling Craft apps. Copyright (c) 2026 AlienTech Software and the NoteCraft
contributors; the required notices are in [NOTICE](NOTICE). The koala artwork is not covered by
it: the owner generated it with a licensed AI tool, see [ATTRIBUTION.md](ATTRIBUTION.md).
