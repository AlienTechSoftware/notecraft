# Known gaps and risks

Last reviewed: 2026-11-06. An honest list of what is missing or unproven. Remove an item when
it is fixed and tested, not when it is promised.

## Browser demo storage

The standalone demo and invitation sessions keep notebook files only in the current tab.
They show a session-only notice and use **Kept in this tab**, rather than **Saved**.
Reloading or closing the tab still discards those files; this is not durable notebook storage.
Standalone preferences can be retained separately in browser local storage.

After note edits or notebook-file changes, the demo requests the browser's normal close/reload
confirmation. Autosaving into the virtual file system does not clear that warning. Changing
preferences alone does not arm it. Browser dialogs require user interaction and are not reliable
for every mobile shutdown path, so copy any notes you want to keep before leaving the demo.
Playground hosts with the Files API continue using their existing persistence path.

## Android

The Android app (`android/`, from 2026-11-13) runs the same window as the desktop in an APK
built by the Packaging workflow. What it does not do yet, each said in the window where it shows:

- **Fingers and pens.** winit 0.30 gave every Android touch a force, so NoteCraft took every
  finger for a pen: a tap on the page in Type picked up the pen (issue #665). The vendored winit
  (`vendor/winit/NOTECRAFT.md`) now gives a force only to a stylus or its eraser end, and cancels
  a contact Android marks as a palm. Checked by build and unit test, not yet on a device.
- **Checked on an emulator, not yet on a phone.** On 2026-12-03 the x86_64 APK ran on an
  Android 15 emulator (`android/smoke.sh`): install, launch, the first-use wizard, the Welcome
  notebook and typing into a title passed. The check that a typed title is still there after
  NoteCraft is stopped and reopened failed and is not yet explained. The arm64 APK starts there
  through ARM translation. No physical phone or pen was tried; the Packaging workflow's
  `android-smoke` job runs the same check, and does not yet hold back a release.
- **Android start can hang on the CI emulator.** In 2 of the 5 nightlies from 2026-12-05 to
  2026-12-08, NoteCraft logged that it picked Vulkan and then never opened its window, on the
  emulator's software Vulkan device (`-gpu lavapipe`). Not explained yet, and not seen on a phone
  because none was tried. `android/smoke.sh` now keeps the log and thread stacks of a hung start
  (`smoke-hang-*.txt` in the `diagnostics-android-smoke` artifact) and tries once more.
- **Folders are browsed in the window, not with Android's pickers.** Open, Import, Change
  notebooks folder, Add file or picture and Print out list folders in NoteCraft's own browser
  (`crates/ui-egui/src/browse.rs`, issues #636, #657). Folders outside the app's storage (a
  Syncthing or cloud folder) need "All files access" (Android 11 and later) or the storage
  permission (8 to 10), which the browser asks for. Saving to a chosen place (a picture, a PDF,
  diagnostics, a backup or copy folder) still shows "Android cannot show this file dialog yet".
  Android's own pickers return `content://` addresses, which NoteCraft cannot read as folders.
  Change notebooks folder can create a subfolder before choosing it. Use the default notebooks
  folder returns to the app-specific location used at startup (issue #725).
- **The system clipboard holds text and HTML** (issue #671), through the Java activity. Pictures
  can be pasted from it, not copied to it. Ctrl shortcuts from a hardware keyboard depend on the
  vendored winit's modifier report, which was not tried on a device.
- **The soft keyboard composes** (issue #672): suggestions, autocorrect and conversion go through
  `InputView`'s input connection. Checked with Gboard on the emulator for Latin text; no CJK input
  method, swipe typing or physical phone has been tried. The keyboard does not capitalize sentence
  starts by itself, since it cannot see the text before the caret.
- **TalkBack reads the window** (issue #673) through the vendored `accesskit_winit`. On the
  emulator TalkBack saw the ribbon, buttons and page text, placed where they are drawn.
  Explore-by-touch and double-tap were not tried (the emulator could not inject them), nor focus
  order in the compact layout. Under ARM translation the bridge is off.
- **arm64 and x86_64 only.** No 32-bit ARM build; the x86_64 APK is built for emulators and not
  published.
- **Until the repository has a release key**, each nightly APK is signed with its own key and
  cannot update another night's in place (`docs/releasing.md`, Android signing).

The phone-width layout (`crates/ui-egui/src/compact.rs`, issue #12) applies to any window
narrower than 600 points, on Android, a narrow desktop window or the browser build on a phone.
In the browser build a finger pans the page and a tap places the caret, as on Android (issue
#668); before, the web shell passed a finger on as a mouse, so a drag selected or drew. The
browser build has not been tried on a physical phone.

## Product

- **Dictation needs real speech and device acceptance.** The desktop packages and the
  `voice` source build support reviewed text insertion through a local whisper-cli/model.
  Real recognition, device permissions/disconnects, and Windows/macOS voice paths
  remain unverified. Inline code/math targets, tables, source view, and cross-block
  selections are unsupported. Model language capability and transcript language
  metadata are not detected. Literal punctuation that the format cannot preserve
  is rejected without changing the page, retaining the draft. Faulty recognizer output can
  grow on disk until timeout; memory reads are bounded. Crash leftovers are cleaned on the next
  job, not launch.
  Conversation, hosted providers, synthesis and browser capture are later work.
  See [dictation](how-to/dictate.md).

- **Portable sharing uses a save-and-share fallback.** File > Export, File > Share and
  Home > Send Page share a reviewed, original-format folder export. Download-enabled
  browser hosts receive a ZIP. Native share sheets and automatic mail attachments are
  not integrated yet on any native platform. No OneNote or PDF writer is advertised.
  See [portable-export.md](portable-export.md) for scope, dependencies and limits.

- **Ctrl+A, Ctrl+C, Ctrl+X and Ctrl+V reach the words**, from 2026-10-19. None of them was
  bound anywhere in the window before that: a left-to-right paragraph is an egui text box
  and egui answered them by itself, so the gap only showed where egui was not drawing. That
  is a lot of places. In a right-to-left paragraph, which NoteCraft draws itself, Ctrl+C did
  nothing and Ctrl+A selected nothing. A selection spanning paragraphs belongs to no text
  box, so neither did it. And nothing at all answered paste: boxes answer Ctrl+C and Ctrl+X
  in `containers.rs`, no key answered Ctrl+V, so a box that had been copied could not be
  pasted into an empty one and the ribbon's Paste button was the only way in. The keys are
  read once a frame in `app::clipboard_keys` and sent to the same handlers the ribbon uses.
  Nothing is done while an egui text box holds the keyboard, or the words would be pasted
  twice. Ctrl+A again, with the paragraph all selected, widens to its note container and then
  to the whole page, as OneNote's does (issue #536); the status line says which is selected.

- **Import is not finished.** It is a requirement, and the scope is import only
  (owner's decision, 2026-10-17). `notecraft-cli import onenote` turns a folder of `.one`
  section files into notebooks, section groups, sections, pages and sub-pages, with pictures
  and attachments, in HTML or CommonMark + GFM. It was run on 443 real backup files (see
  `docs/research/onenote-file-format/real-files.md`). Notebook and section colors are read from
  `.onetoc2` when available and section colors from `.one` metadata; arbitrary source colors
  map lossily to NoteCraft's named palette. A `.onepkg` package, given on its own or found in
  the folder, is unpacked (LZX or MSZIP cabinet) into a temporary folder named after it and
  imported as a notebook of that name. A package's names are checked so nothing is written
  outside that folder. The window's Import notebook folder and Import File use the same reader
  (issue #19): the chosen folder is one notebook, its subfolders section groups, and each
  section is read by NoteCraft's native reader. Sections it cannot read are listed with their
  reasons in `import-errors.txt`; readable sections still import. If no section can be read,
  no notebook is created, and the error explains how to retry after saving the section from
  OneNote as a `.one` file or unlocking it.
  Sections keep the order the notebook's `.onetoc2` gives them, and OneNote's
  `OneNote_RecycleBin` of deleted sections is left out.
  Sections and tables of contents in OneNote's OneDrive packaging ([MS-ONESTORE] 2.8 over
  [MS-FSSHTTPB]), the format of notebooks downloaded from OneDrive and of OneNote for
  Windows 10, are read too (`crates/onenote/src/packaged.rs`). Only the current version of
  each page is read; a data element split into fragments is skipped, and a cloud file card
  (a link to a file on OneDrive) has no bytes in the file to bring over.
  Handwriting and drawings are read as strokes, from facts [MS-ONE] does not give (see
  `docs/research/onenote-file-format/ink.md`). A page with ink keeps its boxes where OneNote had
  them only when OneNote's boxes hold all of the page's blocks. Otherwise the text is laid out
  in order, the ink keeps its page positions, and the page warns that the strokes may not line up
  with the content. Text wraps
  differently, so a mark over words can sit a little off. A very full page has its pen
  readings thinned, then strokes from the end left out, and the page says how many. A page
  nested too deep or too large to read whole says that some ink may be missing.
  Not checked: placement against OneNote side by side, ink inside outlines, and replay order.
  The tests use ink built by the test writer; one real three-page section was imported by
  hand. Not carried: recognised text of handwriting.
  Tags come over in a section of text and tables (issue #575): To Do and Done become task boxes
  with their ticks, the built-in tags NoteCraft has become their marks, and other tags keep
  their names as words; Find Tags finds them in both page formats. A section that also has
  pictures, attached files or ink is read by the reader that carries those, which does not keep
  its tags yet. Still missing: page dates and importing password-protected sections.
  Underline and equation structure have nowhere to go in the page formats.
- **Equations are KaTeX's TeX, not all of LaTeX.** No packages, no chemistry (`\ce`), no TikZ, and
  no visual formula editor. The engine (RaTeX) is young and has one main author; it is pinned to
  one version, and a smaller engine of our own is the fallback. Arabic, Hebrew and Chinese inside
  `\text{}` are drawn in the page's font; how they line up with the maths is judged by eye only.
- **Mermaid diagrams are drawn in the page.** The code view shows their source as text, and a diagram kept as a file of its own (`.mmd`) is listed there and is not drawn by the page. Saving the drawn picture beside the page
  is not built, nor are zoom and pan, nor a double click: a single click opens the source. The renderer (`mermaid-rs-renderer`) is young, with one
  main author, and pinned to one version. Large graphs are refused (150 lines), its pie, Gantt and
  chart styling is plainer than Mermaid's own, and only what it can read is drawn. Vega-Lite charts
  from data are not built.
- **The page editor has edges.** Both formats are written on in their finished look, block by
  block, and written back to the page's own format. But a page whose markup the writer cannot
  reproduce exactly is opened read-only rather than risking it, and a table, a picture or a
  horizontal rule cannot be edited in place: only the blocks around it.
- **Text is smoothed in grey, not ClearType.** egui anti-aliases text in one shade, where
  Windows' own text uses the screen's red, green and blue sub-pixels, so NoteCraft's text looks
  a little softer than other Windows apps' at 100% scaling. The interface's Latin text is drawn
  in Ubuntu Regular rather than egui's Ubuntu Light (issue #841), and with a Chinese interface on
  Windows, Chinese is drawn in Microsoft YaHei when it is installed. Off-screen pictures show
  heavier strokes; that this narrows the gap on a real Windows 10 screen at 100% scaling is
  expected but not yet checked. Closing it needs sub-pixel text in egui itself.
- **No bold or italic font.** egui bundles none; the preview uses colour and slant for emphasis.
  A bundled font family is the fix and needs a licence check.
- **Installed font selection is in progress.** The desktop font catalog can discover and load
  regular installed faces. Fonts named by a page are registered for the editor and preview;
  missing fonts are reported and fall back. The desktop ribbon can apply a family to a whole
  selected line, selected container, safely mapped partial selection, or text typed at the
  caret, including safely mapped selections across paragraphs. Selections that cannot be
  mapped without losing formatting are refused.
  Bold and italic faces are not loaded. Windows and macOS discovery have not been tested on
  those platforms. Browser local-font permission and access are not implemented.
- **Add Font does not register fonts with the operating system on Windows.** Font files chosen with Add Font are copied into the
  user's fonts folder (`%LOCALAPPDATA%\Microsoft\Windows\Fonts` on Windows, `~/Library/Fonts` on macOS, `~/.local/share/fonts` on Linux). NoteCraft reads that folder
  and lists the fonts, but Windows and other applications do not see them until each font is also
  registered under `HKCU\Software\Microsoft\Windows NT\CurrentVersion\Fonts` and announced to the system.
  A page that uses such a font draws it in NoteCraft and falls back to another font in WordCraft or a browser.
  Registration is not implemented on any platform. The add-font control is desktop only (Windows, macOS, Linux).
- **Font size is in progress.** The ribbon can size a selected line, text in a selected
  container, safely mapped selections within or across paragraphs, or text typed at a plain
  caret. Ambiguous selections are not supported and are reported rather than changed.
  The font controls show the current explicit value, `Default` for inherited defaults, and
  `Mixed` when a selection has different values. Ambiguous selections show the control name.
- **Underline, subscript and superscript are in progress.** The ribbon can toggle them on
  an entire selected line or container, with undo, and can format newly typed text at a plain
  caret, and safely mapped partial selections. Table cells, selections across lines, some
  selections that cross markup, and turning off a mark inherited at the caret are not supported yet; the
  controls report this rather than changing the page.
- **Bold, italic and strikethrough are in progress.** Safely mapped partial selections and
  newly typed text at a plain caret can use these marks. Across-line selections and turning
  off a mark inherited at the caret are not supported yet; the controls report this rather
  than changing the wrong text. Ctrl+B, Ctrl+I and Ctrl+U invoke the existing Bold, Italic
  and Underline actions from focused page text (Command on macOS). Their selection limits
  are the same as the ribbon actions.
- **Link limits.** A hand-written relative path can break when the target moves. Links copied
  from the notebook tree include the node's ID to find it after it moves within open
  notebooks. Insert > Link can find a notebook, section or page by name. The live editor
  still has limits on clicking links inside table cells and mixed-direction lines. Typed
  web addresses become links when a space or newline ends them in a paragraph, heading,
  list item or quote. This automatic linking is unavailable for table cells and pasted text.
- **One weight per bundled script.** Arabic, Hebrew, Devanagari, Georgian, Chinese, Japanese
  and Korean draw from bundled Noto faces (the CJK one is 16 MB, most of the app's size), but in
  one weight each and with Simplified Chinese forms for characters the CJK scripts share; a
  Japanese or Korean reader may see a few unfamiliar shapes. Scripts outside these seven still
  draw as boxes.
- **The Welcome notebook is in sixteen languages, and fifteen are machine translated.**
  `docs/demo/DemoNotebook`, built by `cargo xtask demo` and carried inside the app, appears in an
  empty notebooks folder on the first start and comes back from the File screen. English is the
  source. The other fifteen (four of them right to left) were translated by an AI model, and each
  translated page says so at its foot and asks for corrections. Every language has the same pages in
  the same order, including the one on the code view.
- **Most of the interface's translations are unreviewed.** Every interface language has a row
  for every string in `i18n/en.tsv`, the English source, so none falls back to English. The rows
  that filled the gaps on 2026-12-10 (about 1,470 per language for most), the complete Brazilian
  Portuguese catalog, the complete Hungarian catalog (issue #869), the complete Italian catalog
  and the complete Ukrainian catalog were translated by an AI model and no fluent reader has
  checked them;
  `SKILLS/nc-uiux-i18n` says what a review covers. Arabic, Hebrew, Persian and Urdu text still
  runs in a window that is not mirrored right to left.
- **No icons of the user's own** on a notebook or section. Colours are there (nine of them,
  on notebooks, section groups and sections); a chosen icon or picture is not.
- **Rule lines are a window setting, not a page setting.** View, Rule Lines draws none, lines
  or squares behind every page, and the choice is remembered; the page itself carries no
  setting, so it does not travel with the notebook.
- **Authors and the account (issues #292, #304).** NoteCraft has no online accounts.
  File > Account says so, and keeps one thing: a name, in the settings, that every save
  made with it notes in the page it changed (`notecraft:authors` and `notecraft:edited-by`
  metas in HTML, `authors:` and `edited-by:` in CMGFM front matter), in the same write as the
  words. A page no save with a name has changed keeps none and is "unknown author"; nothing is
  labelled after the fact. History > Find by Author lists the names in the open notebooks
  with their page counts, then the unknown pages, and opens a page from the list; Hide Authors
  takes the "Changed by" line from under the title and leaves the names in the page. **Not
  built:** authors per paragraph, as OneNote marks them (a page knows who changed it, not
  which lines); a CMGFM page without front matter has nowhere to keep names and keeps none.
- **Meeting Details (issue #283)** reads a calendar file the person chooses (`.ics`, as calendars
  export and invitations carry) and remembers it for next time; it connects to no calendar
  service. It shows one day's meetings, earliest first (previous day, today, next day), what
  will go on the page, and inserts the one picked as ordinary lines: the title, when, where,
  the link (web addresses only), the organizer, who was asked, whether it repeats, and the
  agenda. A UTC time is shown on the person's clock; a time on a named zone's clock is shown
  as written with the zone's name, because NoteCraft has no zone database to move it; a
  whole-day event shows its days. Repeats are laid out for daily, weekly (with weekdays),
  monthly (by date) and yearly rules with intervals, counts, end dates and taken-out days;
  any other rule shows the meeting on its first day and says so. **Not built:** reading a
  calendar app or account directly, and a time on a named zone placed on the person's own day
  when the zones differ.
- **Follow-up Task (issue #551)**, in Home > Tags, makes a task from the words selected, or the
  caret's line, as OneNote's Outlook Tasks does: due today from the button, or Tomorrow, This
  Week (Friday), Next Week (next Friday), No Date or a day typed in from its menu. The task is
  shown for review first (title, due day, notes, and the `notecraft:` link back to the page,
  which can be left out), then written as a calendar task file (`.ics`, a `VTODO`) and opened in
  the task list the system has for such files, or saved in a folder the person picks. The page
  and its To Do tags are not changed, and no account is needed. **Not built:** creating the
  task in a task service directly (Outlook, Microsoft To Do, Google Tasks), a flag on the line
  that stays tied to the task, and marking the task done from the page. Not in the browser build.
- **Dock to Desktop (issue #267)** makes the window a column up to 420 points wide down the
  right of the screen, as tall as the screen and kept above other windows, folds the
  notebooks and the ribbon away, and puts the window, the panes, the ribbon and the window's
  level back when pressed again. The page, its caret and the autosave carry on. Window state
  only: nothing is saved. **Not built:** moving other windows aside (no platform reserves the
  space yet; Windows' application bar would), the taskbar's room (the screen's whole height is
  used), docking to the left, and the browser build, which has no window to move.
- **The ribbon is a first pass.** Home, Insert, Draw, History and View with Office-style
  groups, a Styles gallery, a Tags gallery and a File screen. Page Versions previews saved copies and restores their editable content without rolling back
  the current page title or order. A version keeps the page's ink and attachments too, and
  restoring it brings them back (issue #553); one taken before that keeps its words alone. The
  notebook recycle bin can restore or permanently remove pages, sections and groups; deleting
  an entire notebook is not supported. File > Info > Backups (issue #552) keeps dated copies of
  every open notebook in a folder the person chooses, on a schedule or with Back Up Now, and
  removes the oldest beyond the number kept. Open Backups lists them, shows a backup's
  sections and pages, and copies a page, section or group back into its notebook, or a whole
  backup in as a new notebook, never over what is there. **Not built:** backups in the
  browser build, a progress bar for a large notebook, comparing a backed-up page with the
  current one, and backing up a notebook that is not open. History's Authors group works (below). The Review tab
  has Check Accessibility (issue #520): a panel beside the page lists pictures with no
  description, links whose words do not say where they go, empty headings, headings that skip a
  level and tables with an empty header row, each with how to put it right and a Go to button
  that takes the page there (a picture is selected, ready for its Alt Text); it checks again as
  the page changes, in either page format. Its Proofing group (issues #276 and #524) has
  Spelling (F7): a pane beside the page lists the words spelt wrong in reading order, table
  cells included, and underlines them in red; for the word chosen it offers corrections with
  Change, Change All, Ignore (until NoteCraft closes) and Add to Dictionary (kept in
  `dictionary.txt` beside the settings), and the page's menu over such a word offers the same.
  Code, maths, pictures, web and file addresses, words with digits and words in capitals are not
  checked, and words in another script than the proofing language's are counted, not marked.
  Language picks the proofing language, kept apart from NoteCraft's own language; Automatic
  follows the system's. The words come from the Windows spell checker on Windows, and from
  Hunspell dictionaries on every platform (the system's folders, LibreOffice's on Windows, and
  the person's own `dictionaries` folder beside the settings, which Add Dictionaries opens). A
  language with no dictionary says so and marks nothing. Thesaurus (Shift+F7) looks up the word
  at the cursor, or one typed in, in a MyThes thesaurus (`th_xx_YY_v2.dat`) for the proofing
  language, and Insert puts a synonym in its place. Corrections and synonyms keep the word's
  formatting and link, and Undo takes each back. Words spelt wrong in table cells, and in a line
  with a picture or an equation in it, are listed and gone to but not underlined, as Find on this
  page's places there are not lit. **Not built:** marks while the pane is shut
  (check as you type), a language per paragraph or per page, the page title, grammar, the
  macOS and Android spell checkers (Hunspell dictionaries work there), a thesaurus from the
  operating system, and dictionaries bundled with NoteCraft. Missing tab: Help. Other controls that are not built
  say so rather than doing nothing. In a narrow window (docked to the side, a phone) the room
  round each tab name closes first, and the names that still do not fit are under More tabs
  (»), the tab in hand always on the strip.
  Ctrl+F1, or the chevron at the end of the tab names, folds the ribbon to its tab names and
  gives the page its room; a tab clicked while it is folded shows its commands over the page
  until one is used, the page is clicked or Escape is pressed. The choice is kept.
  The ribbon display menu also switches between the full Classic Ribbon and the
  single-row Simplified Ribbon. More commands opens the active tab's full set.
  The layout choice is kept separately from folding.
- **Find Tags is a first pass.** Home > Find Tags opens a Tags Summary beside the page. It lists the
  tagged lines of this page, this section, this notebook or every open notebook, grouped by tag, by
  section or by page, with a count to each group (issue #565), can keep only the To Do items not yet
  ticked, and takes the caret to a line when it is clicked. Create Summary Page writes the lines
  listed on a new page in the open section, each with its tag and a link back to its page (issue
  #537). It lists what the pages said when it last looked; Refresh looks again. OneNote's grouping by
  date and its search box are not built.
- **Desktop note windows and Quick Notes are implemented.** View > New window (Ctrl+M)
  starts on the current page with independent navigation and zoom. View > New quick note
  (Ctrl+Shift+M) creates a durable page in the local Quick Notes section and opens a compact
  editor. Same-page text and ink edits detect stale saves; unsaved conflicts can be kept as
  a sibling page or explicitly discarded before reloading. Browser and mobile multi-window
  controls explain the desktop requirement. Native desktop backends need their own window
  lifecycle verification; this change does not supply cross-process locking or automatic
  edit merging. See [Note windows](note-windows.md).
- **Page zoom scales the document.** The View tab has large Zoom Out and Zoom In buttons,
  a percentage selector, 100% reset and Page Width; Ctrl+mouse wheel adjusts the same zoom.
  Text, pictures, diagrams, equations, handwriting, tables, container outlines and rule
  spacing scale together. Container move handles sit above the outline so they do not cover
  its border. Very wide zoom levels can extend beyond the reading column; horizontal panning
  is still a separate improvement.
- **Right-to-left text works; the window around it does not know yet.** Arabic and the other
  right-to-left scripts draw, joined and in the right order; a page, a paragraph or a run can
  be given a direction; a right-to-left line hangs from the right edge with its bullet, box
  and tag mark on that side; and a line that mixes the two directions is laid out by the
  Unicode algorithm, so `السعر 123 ريال` keeps the number as `123`. **Fixed on 2026-10-19:
  the page's direction now reaches the paragraphs on it.** It was read from the file and
  carried into the painter, but the rule that used it asked the paragraph's own first letter
  first, so every line with a letter in it answered for itself and the page was consulted
  only for a line of digits or an empty one: setting a page of English to right to left
  moved nothing, and setting a page of Arabic to left to right moved nothing either. The
  order is now the paragraph's own mark, then the page, then the paragraph's first strong
  letter, which is what `dir` on a containing element does in a browser and what a section
  direction does in Word. `notecraft_model::direction_in` is the rule and
  `crates/ui-egui/tests/rtl_quality.rs` measures it through the page painter. What is still
  missing: the window is not mirrored (the tree stays on the left whatever the page says),
  and the isolates the Run buttons write are kept in the file but not yet honoured when the
  line is drawn. Selecting inside a right-to-left line does work; see the caret entry below.
- **Two faults a writer of Arabic hit at once, both fixed on 2026-10-19.** The owner typed a
  numbered list in Arabic and dragged across a sentence, and found both. (1) **Enter split
  the line in the wrong place.** A caret arriving in a right-to-left line was left at
  character nought instead of at the end of the words, so Enter cut in front of the first
  letter: the whole sentence moved down into the new paragraph, an empty one was left above
  it, and the next thing typed ran on to the end of the sentence rather than starting a
  line. Three numbered lines came out crammed into one paragraph. A line with no
  right-to-left text in it never showed this, because egui's own text box puts an arriving
  caret at the end; `write_rtl` does the same now. (2) **A selection hid the words it
  covered.** The fill is opaque and was painted after the glyphs, so a drag across an
  Arabic sentence left a row of blank boxes where the sentence had been - which reads as a
  selection that does not work, and is what was reported. It is painted into a place kept
  for it behind the words now, the same way the shading behind a container is. **And a
  third thing had to be right before any of that could be seen:** the wash was drawn in
  `row_selected`, which is tinted from the panel because a selected row of the tree sits on
  the panel, while the page is drawn on `editor`. In a theme that keeps those two colours
  apart the band landed on the page in a colour the page already was, so the words were
  selected, the band was painted and nothing could be seen. The page has its own
  `selection` token now, tinted from `editor`, and the contrast test checks for all 14
  themes that it can be seen against the page and that the words on it stay readable. Both are
  measured in `crates/ui-egui/tests/ui.rs`, the second by counting the glyph pixels that
  survive under the selection. **A third, found the same evening and fixed with them:** a
  drag that began on a paragraph the caret was not already in did nothing whatever - no
  caret, no selection - because a finished block answered a click and nothing answered a
  press that moved. That is how a reader selects words, so the first drag on any paragraph
  was inert. The drag is now read from the pointer itself at both ends rather than sensed on
  a widget: a widget laid over the words to watch for it takes the pointer away from the
  words underneath, links included, which five tests said twice.
- **Paragraph direction is in two places on the Home tab**, as of 2026-10-19: in the
  alignment menu, where Word and OneNote keep it, and in the Direction group beside the
  page's own, because a writer who has gone looking for the direction controls should find
  all of them together rather than be sent back to a menu under an alignment button. Both
  carry the pilcrow with an arrow that Word, LibreOffice and the Office web apps use for it;
  the lines-with-an-arrow pair stays for the whole page. Not built: a keyboard shortcut for
  either. Word's are Ctrl with the left or the right Shift, which tells the two Shift keys
  apart, and egui reports one modifier for both.
- **A right-to-left page title is drawn, not typed into, until it is clicked.** The title
  is an egui text box, which lays the letters of an Arabic word out the right way and then
  puts the next word to the right of it, so every Arabic page showed its own name with the
  words backwards. A right-to-left title is drawn by the bidi painter now and becomes a
  text box when it is clicked. **Not built:** the words are still backwards while the title
  is being typed in, which needs the page's own caret in the title box.
- **The demo has a page with right-to-left in every element** - كل عنصر في العربية, under
  the Arabic How to - which is the corpus to look at after any change to text drawing.
  **Known from it, and not fixed:** a numbered item is written `1.` with the full stop on
  the right of the number, as in a left-to-right line; a browser writes it on the left,
  `.1`, in a right-to-left list. The number itself does sit on the right of the line, beside
  the words, in both formats: measured through the page painter on 2026-10-29.
  **Fixed on 2026-10-29:** a line on a right-to-left page that starts with a Latin word,
  such as `TODO: راجع هذه الصفحة`, hung from the right edge but read left to right inside
  it, so `TODO` was drawn at the far left end of the line. parley takes a paragraph's base
  direction from its first strong letter and cannot be told otherwise, so the bidi painter
  now lays such a line out with the page's direction mark in front; the drawing, a click,
  the caret and the arrow keys all use that layout. `crates/ui-egui/tests/rtl_quality.rs`
  measures it.
  **Found there and fixed:** a picture low on a long page was drawn nothing at all tall,
  because egui fits a picture into the height the layout has left and a page that scrolls
  has none once the blocks above have filled the view. It was not a right-to-left fault -
  it hit every language - and it stayed hidden because every other picture in the demo sits
  near the top of its page.
- **An arrow key moves the caret the way it points**, through a line that mixes Arabic and
  Latin, since 2026-10-19. It did not before: the caret is kept as a byte offset and nothing
  else, parley's own visual step is sensitive to affinity, meaning which side of a direction
  boundary the caret sits on, and a byte offset cannot carry that, so the step read the
  wrong side back. Holding the right arrow in `السعر 123 ريال` cycled bytes 12, 13 and 14
  for ever and the caret never left the digits. A step is now taken by where the caret is
  drawn - the nearest place to stand further along the line the way the arrow points - which
  cannot cycle and needs no affinity; a step off the end of a line is still parley's, and
  affinity does not arise there. `crates/ui-egui/tests/rtl_quality.rs` walks four lines both
  ways and checks the caret never goes backwards and reaches the far end.
- **The caret keeps off the vowels.** A letter with a haraka on it is two shaped clusters,
  so the arrow keys used to stop inside it and a click could land there: a caret in a place
  the eye cannot see, and a Backspace that takes the vowel off a letter that looks
  untouched. `bidi::step` and `bidi::hit` carry on past a mark now, for Arabic, Hebrew,
  Syriac, Thaana, Thai, Cyrillic and the Latin combining accents. A general answer is
  Unicode grapheme breaking, which would want a crate of its own.
  `crates/ui-egui/tests/rtl_quality.rs` measures this and five other things a writer of
  Arabic would notice. **Not built:** a triple click that takes the line, and sorting names
  by Arabic collation rather than by code point.
- **Each word of a right-to-left line is placed by NoteCraft.** egui lays the letters of an
  Arabic or Hebrew word out the right way, but puts the next word to the right of the one
  before it, so a line of them came out with its words backwards; the owner read one on
  2026-10-19 and said so. `bidi.rs` draws each word on its own and places them from the
  right edge of the run leftwards, with the gaps measured rather than left in a galley.
  **That now covers the window as well as the page**, from 2026-10-19: every row of the
  notebook tree and the window's title band draw their label through `bidi::line_at`, so a
  section called `الصور والملفات` is no longer listed as `والملفات الصور`. The tree was the
  most visible instance left, because it is on screen all the time. **The rest of the window
  followed in issue #857**: every other label, button, menu, hint and field placeholder handed
  egui a whole string, so a Hebrew or Arabic interface read its multi-word labels backwards
  (`הוסף דף`, Add page, as `דף הוסף`). NoteCraft's copy of epaint (`vendor/epaint/NOTECRAFT.md`)
  now puts the words of each row in reading order after the rows are broken, so a wrapped
  hint starts on its first row, a number keeps its digits in order, and brackets round an
  English phrase inside a Hebrew sentence are mirrored, as a Hebrew reader expects.
  `crates/ui-egui/tests/arabic_layout.rs` and `rtl_quality.rs` measure it. **Not done:** the
  window is not mirrored for a right-to-left language (labels still hang from the left), and a
  caret placed by a click in a right-to-left field of egui's own, such as the search box, lands
  by position, which is a character or two off in a long phrase.
- **The caret in a right-to-left line is NoteCraft's own, and it is new.** egui cannot place
  one there (`crates/ui-egui/tests/arabic_layout.rs` measures why: it counts glyphs where it
  means characters), so a line with Arabic in it is drawn by `crates/ui-egui/src/bidi.rs` and
  written in with a caret of ours: parley says which character a click landed on and which
  way a step moves, egui still draws. Selecting works there too, by dragging, with Shift and
  the arrows, and a double click takes the word under the pointer. **The selection is drawn
  as one unbroken band to a line** since 2026-10-19: a right-to-left line is drawn word by
  word with the gaps left empty, so the selection began life as a rectangle per word and
  showed the page through every space. A gap no wider than a space is closed now; a wider
  one is left, because on a line of two directions the selected text really is in two
  places. **A selection spans paragraphs** since 2026-10-19, which is the
  difference the owner saw beside OneNote that day: a drag that leaves the paragraph it
  began in keeps going, every paragraph it covers is drawn with a band behind it, and Copy,
  Cut and Delete act on the whole of it. A caret belongs to one block, so a selection that
  leaves it is kept beside the caret as `pageedit::Across` and reported by `ui.inspect` as
  `across`; while one is open no block is a text box, because a text box would hold a
  selection of its own and fight with it. What it does not do yet: typing over such a
  selection replaces it (today the keys that are not Delete or Backspace are ignored while
  it is open), dragging past the top or bottom of the page does not scroll, and Ctrl with
  the arrows to step by word is still missing.
- **The caret is egui's, not ours.** Each block is an egui text box, so there is no caret of
  our own across blocks: no caret movement by visible step in mixed text. A selection may
  span blocks now (see above), but it is kept beside the caret rather than by it, and while
  one is open the page stops being text boxes altogether. The sibling WordCraft owns its whole text pipeline (shaping, line boxes,
  hit testing) and gets this right; matching a mature editor means a text crate of our own
  over parley or the same house stack. Decision pending.
- **Printing draws pictures of the sheets.** File > Print and Ctrl+P lay the page, or every page of
  its section, on sheets of the chosen paper, orientation and margins, preview them, save them as a
  PDF, and send them to a printer. Each sheet is a picture at 200 dots per inch, so the PDF's words
  cannot be selected or searched. A sheet ends at a blank row where it can, otherwise a line may be
  cut. Sending to a printer lists the system's printers in the dialog, with the default chosen, the
  printer printed on last remembered, copies and two-sided printing; it uses CUPS on macOS and
  Linux and the Windows print system on Windows; Android and the browser save the PDF only.
  Pages printed together each start on a new sheet; headers, footers and page numbers are not drawn.
- **A dropped file can be copied in, linked, or inserted as a printout.** PDF rasterization is
  native Rust. LibreOffice is still needed to convert Office documents; without a renderer, the
  printout action reports an error rather than creating an incomplete page. **Insert printout on
  new pages** (issue #572) puts each printed page on a new page of its own right after the page,
  in order, titled "<document>, page n of N" and starting with a line naming the document and
  page it is from; the page asked on keeps the document, attached, and a link to each new page.
  The new pages are made before anything is put on the first one: if one cannot be, those made go
  to the recycle bin and nothing else changes.
- **Print to NoteCraft is built but not tried on real printers** (issue #818). A PDF in the
  `send-to-notecraft` folder beside the settings file becomes a printout on a page, sent where
  File > Options > Send to NoteCraft says: Select Location in NoteCraft by default, the current
  page, a new page in the current section, or a chosen section. Options adds the printer. On
  Windows it is the Microsoft Print To PDF driver with a port that is a file in the folder, added
  with administrator permission, and a scheduled task started by the print service's log (which
  the setup turns on) starts NoteCraft. On macOS it is an entry in the Print dialog's PDF menu,
  which opens NoteCraft. On Linux it is a CUPS printer whose backend hands the PDF to the person
  who printed it; the deb and rpm packages add it, Options adds it through pkexec for other builds,
  and a systemd user unit starts NoteCraft. None of these has been tried with a real print yet:
  the tests check the folder, the dialog, the options and the scripts, not a spooler. On Windows
  every job is written to the same file, so a job printed less than a second after another can
  replace it. The Microsoft Print To PDF driver may not write the document's title into the PDF;
  the page is then named "Send to NoteCraft". On Linux the backend writes to the default settings
  folder, so a person with XDG_CONFIG_HOME set elsewhere is not found. Flatpak cannot run the host
  printer setup from Options; AppImage setup through the host's pkexec has not been verified. OneNote's Send to OneNote tool (screen clipping, Win+N) and its other
  Send to options (Outlook items, web pages) are not built. The web and Android builds have no
  print folder.
- **The date and time below a page's title** can be changed or hidden from the page's menu,
  opened over them (issue #541): Change date and time sets the day, month, year, hour and minute,
  and shows or hides the date and the time apart; with neither, the line is taken off the page.
  It is an ordinary line of the page, so it is saved in both page formats and Undo puts it back;
  the page's file times are not touched.
- **A scratch-out gesture erases ink**, when File > Options turns it on (issue #569): a quick
  zigzag of five or more passes over strokes rubs out those it crosses that lie mostly under it,
  and leaves no stroke of its own, as one step for Undo. Over no ink, or not plainly a scratch,
  it stays ink.
- **The clipboard carries text, HTML and pictures, through one boundary.** A copied selection
  is one logical clipboard item: rich-text clients receive HTML with headings, marks, links,
  lists and tables; plain-text clients receive readable text without Markdown syntax. NoteCraft
  reads HTML before falling back to plain text, and a picture on the clipboard is pasted as a
  file beside the page. The shared `arboard` writer keeps clipboard ownership alive on X11 and
  Wayland, and enables Wayland data-control. Not built yet: RTF output and paste, NoteCraft's own
  page format on the clipboard, URL and other registered formats, copy-as-image for selected
  visual blocks, and paste of copied file lists. Those need the Windows clipboard API; see
  [ADR 0001](rfc/uiux/0001-clipboard-boundary.md).
- **A box's right-click menu is short.** It has Cut, Copy and Delete, then the page's entries. OneNote's also has
  Paste Options, Select, Order, Move and Resize, and a small formatting
  toolbar above it; none of those are here yet, and no entry is shown that does nothing. Move and
  resize are the bar and the right edge. A box is deleted without asking, as OneNote does, and
  Ctrl+Z brings it back: the page's history holds whole states of the page, boxes included.
- **A blank box goes only when the caret leaves it on the page.** A box with nothing written in it
  is taken away when the caret leaves it for another box, for open paper, for a picture, or with
  Escape, as OneNote does (issue #21). Opening another page, or a caret moved from outside the
  page (a search result, the control channel), leaves the blank box where it is, and it is saved
  with the page. A to-do box with no words beside it is kept.
- **Block numbers on the metadata line follow only some edits.** The widths of a table and the
  justified paragraphs are kept against block numbers (next entry). They are moved when an empty
  box is given its first line and when a blank box goes, but not yet when Enter splits a line,
  when Backspace joins two, when a box is deleted or pasted, or when Ctrl+Z undoes any of these.
  After those, a width or a justification can sit on the block next to the one it was given to.
- **Spacing is extra room, not the page's whole spacing.** The points are added to the gap every
  paragraph already has, so 0 is the page's own spacing, not no space at all. Block numbers
  follow the same edits as the other marks on the line (see the entry above).
- **Table column widths and justification are still on a metadata line.** The boxes of a page are
  elements in its text, but the widths a table's columns were dragged to (and the alignment and
  shading its cells were given) are kept in the head
  (`notecraft:columns`) or the front matter (`columns:`), and which paragraphs are justified in the
  same way (`notecraft:justify`, `justify:`), so the same disconnect remains for both: another
  program does not see them, and a page whose blocks are rearranged outside NoteCraft may find a
  number against the wrong block. The code view does show them, because it shows the page file's
  head. The reasoning, and what the alternatives cost, is in
  [page-model.md](dom_serialization/page-model.md) section 2.
- **Justification: three things it does not do yet.** A justified paragraph is stretched when it is
  drawn, which is what keeps the page file the writer's own words
  (`crates/ui-egui/src/bidi.rs`, measured in `crates/ui-egui/tests/rtl_quality.rs`). Three edges
  come with that. (1) A click inside a justified paragraph is placed against the unstretched
  words, so it drifts towards the far end of a long line; the caret is put a letter or two off
  where the eye expects. (2) A paragraph that mixes the two directions and reads left to right is
  drawn ragged: kashida has nothing to stretch in Latin words, and the bidi painter has no way to
  widen the spaces between them. A paragraph of one direction is justified either way. (3) The
  stretching is measured in the paragraph's own type, so a line with a run of code or maths in it
  may stop a little short of the column. A kashida also comes only in whole tatweels, because the
  bundled face has no `JSTF` table or elongation axis; `crates/text/src/kashida.rs` says so.
- **A drawing in the code view** is drawn, not shown as a wall of numbers: NoteCraft's own
  painter draws the strokes to fit the room, says how many there are, and Show the code puts
  the SVG one click away.
- **The code view** is the page's folder as it is: every file of the page down the left, the one
  that is picked on the right. The page file is picked when the view opens, and the whole of
  it can be typed in, head included - the owner asked for that on 2026-10-19, against the earlier
  line that only the body could be edited; the page is read again when the view closes, so a
  change to the title or any other metadata line takes effect then. A drawing's SVG can be typed in too - the owner asked for that on 2026-10-19, against the earlier line
  that every file but the page's own is read-only; the view says what the risk is, because the pen's
  readings are in that file. Pictures are shown as pictures, other text is read-only, and a file
  nothing on the page names is marked as not used. The live page is not drawn while the view is
  open, so there is only ever one editable copy of the page on screen. **Not built:** drawing an ink
  file as strokes in the viewer (it shows the SVG as text), and opening a file with the system.
- **Writing a page's text without boxes makes it one column.** The boxes are part of the text, so
  `page.save` with a plain body drops them. An agent that wants to keep an arrangement writes the box
  elements, or calls `page.containers` afterwards.
- **The Quick Access Toolbar is part of OneNote's.** It has Back, Forward, Undo and Redo, a menu to
  choose which show, to put it under the ribbon or to hide it, and the choices are kept. Print and
  Print Preview can be added to it from that menu (issue #538); both open File > Print, whose dialog
  shows the sheets. OneNote's menu also lists Touch/Mouse Mode and More Commands, which are not
  built. Back and Forward are also Alt+Left and Alt+Right and the mouse's side buttons.
  Ctrl+Page Up and Ctrl+Page Down open the page above or below in the page list, subpages included
  when their page is expanded, and stop at the first and last page; Alt+Home and Alt+End go to the
  first and last. Ctrl+Tab and Ctrl+Shift+Tab go round the notebook's sections, each opened at the
  page last open there (kept across restarts). Undo
  covers the page's words and boxes (a typing burst is one step); ink keeps its own undo and has no
  redo, so Redo never brings a stroke back. In a text box Ctrl+Z is still the text box's own. When the
  strip is hidden a small arrow stays, so it can be brought back: OneNote hides it completely.
- **The mini toolbar is partial.** `crates/ui-egui/src/floating.rs` draws it, as data, so any menu can
  float one. Today it floats over the page's text menu with Bold, Italic, Strikethrough, Code, lists,
  indents, Quote, the To Do and Important tags and Clear Formatting. OneNote's also has a font and a
  size box, font colour, the highlighter, Styles and Format Painter: the editor has none of them, so
  they are not drawn. It does not appear on a box's menu (a selected box has no words for Bold to act
  on), beside a text selection, or on tables and pictures yet.
- **Menu entries.** Rows carry OneNote's pictures. Still missing from a box's menu: Paste Options with
  its pictures, Select, Order, Move and Resize.
- **Copy Link to Paragraph** (issue #530) is on the page's menu, for the paragraph it was opened
  over. The paragraph's id is kept in the page's own head (`anchors`) and follows the paragraph
  when NoteCraft saves the page, through edits above it and moves; a paragraph moved by another
  program is found again by its words. A link whose paragraph is gone opens the page at its top
  and says so. Not built: a link to a cell inside a table, a box's own menu entry, and finding a
  paragraph whose words were changed elsewhere as well as moved.
- **Linked Notes** (issue #522) ties each paragraph written while a session runs to a source the
  person names (a web address, a file or a NoteCraft page); the pane lists the page's linked
  paragraphs and opens their sources. NoteCraft does not watch other programs, so nothing is
  linked that was not chosen, and the paragraphs carry no mark in the page's margin yet.
- **Password-protected sections** (issue #523) are sealed whole while locked. While one is
  unlocked its files are ordinary files on disk, readable by any program; a page deleted from it
  then is deleted for good rather than kept in the bin, and a section that is open cannot be moved,
  copied or deleted until it is locked. Locking deletes the plain files the ordinary way, so a
  disk-recovery tool may still find them. A note window of its own (Dock to Desktop) is a separate
  program and is not told when another window locks the section its page is in. A section is
  sealed in memory whole, so a very large section needs as much free memory to lock.
- **Customize the Ribbon** (issue #568) lets the person add, name, order, hide and fill groups of
  their own on any of the Home, Insert, Draw, History, Review and View tabs, from File > Options.
  A group holds a chosen set of 27 commands (the ones that work the same wherever they are
  pressed); commands that need a choice of their own, such as a font or a colour, and the ribbon's
  own groups cannot be moved or hidden yet. A group goes after the tab's own groups.
- **Spoken-word search** (issue #550) searches the timed lines of transcripts approved with
  Insert > Transcribe, once the search box's Spoken words is turned on (setting `audio_search`).
  NoteCraft has no player that can start a recording part way through, so a result opens the
  page at the line said at that time, with the recording's link above it. A recording with no
  timed transcript is counted and named but not searched; nothing transcribes it on its own. The
  pinned search pane does not list spoken results yet.
- **Search in handwriting** (issue #549): once `ocr_models` is set, opening a page reads its ink
  on this computer as Ink to Text does (drawn dark on white, the highlighter left out), and keeps
  what was read in `assets/ink.svg.ocr.json`, with the boxes of its lines in page points. It is
  read again only when the ink changed. Search ignores old readings until the updated ink has
  been read. Search finds those words like a picture's; the result
  says "In handwriting", and opening it outlines the lines on the page and scrolls to them.
  Pages are read when they are opened (or by `ocr.refresh`), so handwriting on a page not opened
  since OCR was set up is not found yet. The recogniser reads printed Latin-alphabet text, so
  handwriting is found less reliably than print, and other scripts not at all.
- **Document previews** (issue #305) show a PDF attachment's pages in the code view, and a DOCX,
  XLSX or PPTX attachment's when LibreOffice is installed (it turns the document into a PDF in a
  temporary folder; the attachment is only read). A preview renders at most 200 pages, one shown
  at a time, and is not searchable or selectable as text: the text tab beside it is. Older Office
  formats (DOC, XLS, PPT, ODT) are listed as other files. LibreOffice is given two minutes
  total. A page that would exceed the preview's image limits can still be opened in its usual
  app, but is not rendered automatically.
- **Live captions** (issue #300) caption the microphone chosen in the bar, recognised on this
  computer by the Whisper program that comes with NoteCraft (or the one chosen for dictation).
  Sound that NoteCraft or other programs play is not captioned: nothing records the computer's own
  output. Words appear a few seconds after they are said, because the recogniser reads the stretch
  heard so far every five seconds; a stretch is at most a minute, and the next starts at once. The
  browser and Android versions have no captions, and a build without the `voice` feature cannot
  open the microphone, which the bar says. Captions are not saved unless Insert into Page is
  pressed. Clear discards earlier words and starts a fresh stretch if listening.
- **Containers are a first pass.** A page can hold several boxes, each with its own place,
  width and blocks; a box is moved by the bar along its top and resized by its right edge,
  and the arrangement is kept in the page's own file. Clicking open paper starts a new box
  where clicked. What is missing: moving blocks from one box to another, boxes that know
  how tall they are (the room under them is guessed), and a picture as a box of its own. The
  blocks themselves stay in reading order in the file, so a page read anywhere else is
  unchanged; if the counts and the blocks ever disagree, everything goes back into one box
  rather than losing a word.
- **Paper and page colour are the page's own.** Format Background on Draw or View gives
  the open page its rule lines or squares and a pale colour behind the words. View's
  Page colour opens the same colour palette directly, including No colour. Both choices are
  written into that page's head (`notecraft:paper`, `notecraft:page-color`), so a page
  keeps them and another page is not touched. The window's own rule-lines setting stays as
  what a page with none of its own is drawn on. **Not built:** a rule line colour, and
  "always create pages with rule lines".
- **Merge into Another Section** is on a section's menu, in the tree and on its tab, as in OneNote
  (issue #517). Its pages, with their subpages, files and ink, go into the section picked, after
  the pages there and in their order; the emptied section goes. The pages keep their ids, so a
  link to one still finds it, and a page whose folder name is taken there gets the next free
  name, its title as it was. Before anything moves, a copy of the section as it was goes to the
  notebook's recycle bin, which is how the merge is undone. Each page's move is noted as it is
  made, so if any step fails the pages moved go back to their places, across drives too, and the
  section is left as it was. A page that is a link to a folder elsewhere is not moved: the merge
  is refused. Pages a sync tool brings in while it runs are moved as well, and the section is
  only taken away once no page is left in it. The engine command is `section.merge`, which
  reports where each page went.
- **Copy link to page**, **to section** and **to notebook** are on the tree's menus, as in OneNote
  (a section's tab in the Tabs layout has its section's menu too). A section's or notebook's link
  opens it at the page last open there, else its first page. The link
  names the page from the notebooks folder down (`notecraft:/book/section/page`), because
  a relative link would depend on the page it is pasted into, which nobody knows when the
  link is copied. It is copied as a Markdown link with the page's name, so pasting it into
  a page gives words to click, and clicking opens the page. A link of this kind cannot
  climb out of the notebooks folder, and a link to a page that has gone says so.
- **One title, not two.** A page carries its title in its head, and the window draws it in
  the title area above the words. A new page's body no longer repeats it. A page from
  before this, or one written by hand, may still open with that title as a heading; the
  live view leaves that heading out rather than showing the name twice, and the file is
  left exactly as it is, so the code view still shows it and another program still sees a
  page with a heading. Renaming moves both, as it did before.
- **The demo notebook** ships pictures and handwriting: every language's welcome page opens with
  the NoteCraft banner in that language, and the page about pictures and files carries a real
  `ink.svg`, drawn by the demo builder with the same crate the pen uses. The banner's words are in
  the picture only where the script needs no shaping; Arabic, Persian, Urdu, Hindi and Hebrew get
  the wordmark, and every language carries the line as words under it, which reads correctly and
  can be searched. Baking those five into the picture needs a text shaping library, which is not
  installed here. Three pages show paper and page colour: the one about writing is college
  ruled, the one about tags is squared and warm, the one about making it yours is teal.
- **Pen and drawing.** The pen writes anywhere on the page, as OneNote's does. The ink of a
  page is `ink.svg` in the page's own folder; a page never drawn on has no such file, and a
  page rubbed clean loses it. The folder is what decides: the page's own text names every
  ink file beside it and names none that is gone, checked when the page opens and after
  every change to it, so a drawing cannot be left unnamed by deleting the line that named
  it. An SVG counts as ink because it carries NoteCraft's namespace, not because of its
  name, so a picture of your own in the page's folder is never adopted as a drawing. The folder is what decides: the page's own text names every
  ink file beside it and names none that is gone, checked when the page opens and after
  every change to it, so a drawing cannot be left unnamed by deleting the line that named
  it. An SVG counts as ink because it carries NoteCraft's namespace, not because of its
  name, so a picture of your own in the page's folder is never adopted as a drawing. It is SVG that also carries the pen's own readings in our
  namespace, so NoteCraft can change a stroke later while anything else sees the picture.
  Built: the Draw tab; five nibs (pen, pencil, fountain pen, brush pen, highlighter); a
  rack the owner arranges, with Add, a right-click menu, a Modify Tool editor for colour
  and thickness, and the whole rack remembered between runs; a pressure sensitivity wedge;
  an eraser that takes away the whole stroke, and Small, Medium and Large erasers that rub
  out only the ink under them, chosen from the eraser's menu and shown as a circle on the
  page (issue #545); undo; Save picture; picking ink up with Select or a lasso to move,
  stretch, delete, turn a quarter either way or mirror it (Draw > Rotate, offered while ink is
  picked up, issue #544); and ten regular shapes - line, arrow, rectangle, rounded rectangle, square,
  ellipse, circle, diamond, triangle and star - drawn by dragging out the two corners they
  sit between. A drawn shape is ink like any other stroke, so the eraser, Select and Undo
  Stroke all work on it; it is not kept as a shape that can be turned back into a perfect
  circle later, and the file does not say which shape it was.
  The window also switches by itself, as OneNote does: a pen that touches the page while the
  caret is the pointer picks up the pen last in hand and that touch draws, and typing with an
  ink tool in hand goes back to the caret, the words landing where it was. Only a contact that
  reports a force counts as a pen, so this works where the pen's pressure arrives (Windows,
  Android, the web build). On a touch screen a finger pans the page in Type, and a tap puts the
  caret where it lands. A finger held still for half a second acts as a mouse, so a long press
  and a drag still selects (issue #670). With automatic switching on, a short finger tap on
  existing editable text while using a drawing tool enters Type and places the caret
  (issue #713). A drag still draws or pans, as set in Draw with Touch.
  Draw > Draw with Touch says whether a finger draws with the tool in hand (issue #667). It is
  offered on Android, and elsewhere once a touch has reached the window. Without an explicit
  choice, the window switches to pen-only when a pen is first used unless the user has
  already drawn with a finger. Finger drawing then remains available through tool switches
  (issue #712). While a pen is on the glass every finger is taken for a palm and goes nowhere, and a
  palm already down when the pen lands lets go first. This is checked with recorded event
  sequences, not yet on a pen tablet (`crates/ui-egui/src/touch.rs`). **Not built:** a palm
  that lands before the pen and draws a stroke with Draw with Touch on keeps that stroke.
  Draw > Collect All gathers boxes and strokes that drifted apart on the open canvas: every
  empty stretch of the page wider than a small gap, across or down, is closed to that gap, so
  things keep their order and nothing ends up on anything it was not already on. Ink over a
  box moves with the box. One Undo puts the boxes and the ink back.
  Alt+1 to Alt+9 pick up the
  pen in that place on the rack, from anywhere, so a tablet's express keys can be bound to
  pens; Alt+0 puts the pen down and goes back to typing. OneNote has no such keys.
  Draw > Ruler lays a straightedge on the page (issue #293): drag it to move it, drag its round
  handle or press [ and ] (Shift for 15 degrees) to turn it, and press the button again to put
  it away. A stroke begun just outside one of its long edges is laid along that edge, so it
  comes out straight. The ruler is not page content and is not saved; it lies where it was put
  until it is put away. Only mouse and pen are handled: there is no two-finger turn yet.
  When a pen is lifted, the hand's tremor is taken out of the stroke (at most a third of a
  point, or an eighth of a wide nib), and a wide nib's edges follow the line over a quarter of
  its width, so a highlighter's edges no longer zigzag (issue #44). Draw > Ink Help opens the
  Welcome notebook's handwriting page in the interface language, or English (issue #296).
  Draw > Automatic Shapes (issue #294), when on, redraws a plain line, a rectangle with sides
  along the page, an ellipse with axes along the page, or a triangle as a clean shape when the
  pen is lifted, keeping the pen, colour, width and place. Recognition is strict: anything in
  doubt (writing, a star, a rounded or turned box) stays as drawn, and one Undo brings back
  what the hand drew. A stroke laid along the ruler is not reread. The choice is kept.
  Draw > Ink Replay (issue #295) draws the page's strokes again in the order they were drawn,
  with play and pause (Space), restart, a stroke back or forward, and 0.5x to 4x. The ink file
  keeps the order of strokes but no times, so every stroke replays at an even speed; the replay
  changes nothing and takes no part in undo. It replays the whole page, not a selection.
  Draw > Ink to Text (issue #271) reads the handwriting picked up with Select or Lasso Select:
  the strokes are drawn dark on white (a highlighter is left out) and read on this computer by
  the recogniser Copy Text from Picture uses, with the models set in `ocr_models`. The text is
  shown for review and correction; with no models, or nothing read, the person types what it
  says. Insert Text puts it in a box of its own where the ink was, one paragraph a line, and
  removes the ink, as one step for Undo and Redo; Cancel changes nothing. The recogniser is
  designed for printed Latin-alphabet text. The UI test verifies manual entry because the
  recognition models were unavailable; handwriting accuracy compared with print is unverified.
  No platform handwriting recogniser is used yet.
  Draw > Ink to Math (issue #272) reads a handwritten equation the same way and shows what was
  read as TeX, with the equation it makes drawn below as it will look, so a wrong symbol is seen
  and corrected (or the TeX typed) before it goes in. Insert Equation puts it where the ink was as
  a display equation (`$$` in CMGFM, display math in HTML) and removes the ink, as one step for
  Undo and Redo. The recogniser reads letters, digits and signs in a row; fractions, roots and
  other two-dimensional layouts are not recognised, and are written in TeX in the review.
  **Not built:** other stencils (protractor); More Colours in the
  tool editor; replaying only selected ink. Pressure is real and measured on Windows (hardest 0.930 over 1223
  readings, 2026-10-18). On Wayland the patched winit passes the pen's pressure on
  (`vendor/winit/NOTECRAFT.md`), not yet measured; on macOS and X11 winit drops the tablet
  fields, so a pen there draws at full pressure like a mouse. On Wayland the eraser end of a
  pen erases with the eraser last chosen, whatever tool is in hand, and the tool stays in
  hand, as in OneNote; on other platforms the eraser end draws like the tip. Tilt is on no
  platform.
  `cargo run -p notecraft --example pen_check` shows what a pen reports.
- **Tables are edited cell by cell**: click a cell to write in it, Tab walks along the row
  and on to the next and grows a row off the end, Escape leaves. While the caret is in a
  table the ribbon offers a Table tab, as Office does for the thing in hand: rows and
  columns can be added either side of the caret and taken out, and the heading row and the
  last column stay. A drag across cells picks the block between them, which Delete empties
  and the tab's Select Table, Select Rows and Select Columns pick the same way; deleting
  rows or columns with a block picked takes all of them. A table is drawn with lines round
  its cells, which the tab's Hide Borders turns off and on for the table the caret is in, and
  only that one; the page keeps the choice with the column widths (below). A column is a fixed width and
  stays that width when the box around it is resized, the way OneNote's does; a border
  dragged sideways changes the column to its left, and the page keeps the widths beside
  the arrangement of its boxes (`notecraft:columns`), because neither CommonMark nor an
  HTML table that must match it has anywhere to put them. The Insert
  tab's Table button opens OneNote's size picker, where the pointer runs over a grid and
  names the size it would make. The Alignment group lines up the words of the caret's cell,
  or of every picked cell, left, centre or right; the column keeps its width, the page keeps the
  alignment on the same line as the widths (`block@row.column=c`), and it moves with its row or
  column when one goes in or out and with its row when the table is sorted. It is drawn where
  the page is written in; a page drawn for the pen (the Draw tab) still shows its cells aligned
  left, as it shows its columns at the usual width. Shading puts one of the named colours a
  section can carry behind the caret's cell or every picked cell (`block@row.column=~yellow`, or
  `=c~yellow` beside an alignment), washed so the words keep their contrast in light and dark
  themes, and No Colour takes it away; it follows its cell the way alignment does, and the pen's
  view does not draw it yet either. Merge Cells makes the picked block of cells one cell
  (a block that cuts through a merged cell grows to take it in); the words of every cell go
  into the first, in reading order with a space between, so none are lost, and the others are
  left empty. Split Cells makes it its cells again and leaves the words in the first. Both are
  one Undo step. The page keeps a merged cell on the same line as the widths
  (`block+row.column=RxC`), so both formats carry it and an older NoteCraft reads past it; it
  grows and shrinks with rows and columns put in or taken out inside it. A merged cell's words
  sit in its first row, which is as tall as they need; sorting splits a cell merged across rows
  (its words stay in its first cell) and keeps one merged along its row with that row. Sort Ascending
  and Sort Descending reorder whole rows by the caret's column (only the picked rows when a
  block of cells spans several), numbers as numbers, empty cells last, the heading on top.
  A row has no height of its own on purpose: OneNote sizes a row by the text in it and
  offers no handle for one, which Microsoft's own help for OneNote for the web says in so
  many words, so a row here grows and shrinks with its words too. Word's Table Properties
  can set a height; if NoteCraft ever does, it should be Word's "at least" rule, where
  content taller than the height still pushes the row down rather than being cut off.
- **A spreadsheet goes to GridCraft**, the open spreadsheet from the same workshop, where
  OneNote converts a table to Excel. The Table tab writes the table out as a CSV file
  beside the page and opens it; the Insert tab starts an empty one and links it from the
  page. Both are greyed when GridCraft is not installed, which is looked for on the PATH
  and in the folder its installer uses (`%ProgramFiles%\GridCraft` on Windows). Checked
  against GridCraft 0.8.0 on 2026-10-19: a table with a comma and a quote in it opens in
  the right cells. The table goes out and comes back: Read back
  from it, beside Convert, puts what the spreadsheet holds into the table it came from,
  quotes and commas undone. Nothing watches the file, because a page would be a strange
  thing to write in if its tables changed under the writer's hands; the way back is a
  button, as the way out is.
- **Undo** takes back changes to the page: Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z, and the two
  buttons at the left of the Home tab. A step is the whole page as it stood - its text,
  its blocks, the boxes they sit in and where the caret was - so anything that changes the
  page can be taken back, including a row deleted from a table or a box deleted whole. A
  run of letters into one block folds into one step, as it does in Word. The history is
  the open page's: it starts when the page opens and goes when another is opened, and at
  most 200 steps or 16 MB are kept. Ink is not in it; a stroke is taken back with Undo
  Stroke on the Draw tab, because a drawing is its own file beside the page.
- **A file in a page's folder** is listed under the page, and each row has a Delete that
  asks before it removes the file from disk. Undo does not bring a file back: the page's
  history holds the page, not the files beside it. A line that linked to the file is left
  as it was written, and shows as a link to something no longer there.
- **Pasting** puts a picture on the page as a file beside it, which egui alone cannot do:
  the clipboard is read through the app's clipboard boundary, because egui hands a window text
  only (see [ADR 0001](rfc/uiux/0001-clipboard-boundary.md)). The page also has
  its own menu under the right button, with paste, cut, copy and the things the Insert tab
  can put there.
- **The Insert tab** carries OneNote's groups. Working: tables, a file attachment, a
  picture, a link, the three time stamps, an equation, a symbol picker, insert space, and
  NoteCraft's own Mermaid diagram. Desktop packages include a Whisper recognizer and model for
  offline transcription. The user reviews the recording's transcript and inserts editable text
  linked to the audio.
- **Screen Clipping** (issue #172) runs the computer's own capture tool. On Windows that is the
  system clipper, and NoteCraft waits for a new clipboard generation. An unchanged clipboard
  is ignored, but a fresh copy with identical pixels is accepted. Custom clipboard commands
  on systems without a generation counter use picture content to detect changes.
  macOS uses `screencapture -i`. Linux uses the first of GNOME Screenshot,
  Spectacle, grim with slurp, Flameshot, the Xfce screenshooter, maim or scrot found. The
  button's list sets a capture command of the person's own: with `{file}` NoteCraft reads that
  file when the command ends, and without it NoteCraft waits for the clipboard. The window
  steps aside while an area is picked, unless the system cannot say whether it is minimised.
  The picture goes under the paragraph the caret was in, as a file beside the page, in one
  step Undo takes back. No area, Cancel, bringing the window back, or two minutes with no
  picture leave the page as it was. In a browser or on Android use the system's screenshot
  tool. NoteCraft on Android cannot paste a screenshot from the system clipboard.
  **Verified:** synthetic capture commands covered insertion and cancellation. Native
  capture tools and real window minimise/restore were not tested.
  **Not built:** NoteCraft's own area picker, and browser screen-sharing as a capture source.
- **Record Audio and Record Video** (issue #261). Record Audio writes the microphone to a WAV
  file beside the page as it is heard. The desktop packages and the `voice` source build carry
  microphone support; builds without it say so instead. Record Video runs FFmpeg with the
  system's camera and microphone, or a recording command the person sets from the button's list
  (`{file}` is where it saves). The file is named by the page and the time it began. A bar along
  the bottom shows the recording,
  its length and level, with Pause, Resume and Stop. Pause closes the microphone; for video it
  ends a part, and FFmpeg joins the parts at Stop (another recorder's parts are linked in
  order). At Stop, or when the device fails, the link goes under the caret's paragraph in one
  step Undo takes back, and what was recorded is kept; a recording with nothing in it leaves
  no file. Closing the window ends the recording and links it. Paragraphs written on the page
  while recording are tied to their moment with Linked Notes' `recording` sources
  (`assets/<name>#t=<seconds>`); opening one in the Linked Notes pane plays the recording from
  there. Clicking a WAV link plays it in a bar with Play, Pause, a position slider and Close;
  a video beside the page plays in a player over the page (issue #548; see Online Video below).
  **Not built:** recording in a browser or on Android, where the buttons say to use the device's
  own app.
- **Stickers** opens a gallery of twelve stickers drawn for NoteCraft (plain SVG shapes,
  no text; `ATTRIBUTION.md`); the one picked is copied into the page's folder
  (`assets/sticker-<name>.svg`, one file however often it is used) and put under the caret's
  line as a picture 96 points wide, so it moves, resizes, deletes and undoes as any picture
  does. **Not built:** stickers of the person's own, and a sticker placed at the pointer
  rather than under the line. Page Templates opens a pane
  of templates by category (Academic, Blank, Business, Planners and the user's own); a click
  adds a page to the open section from one, and the open page can be saved as a template.
  A section can keep a template its new pages start from, chosen at the foot of the pane
  (issue #519). **Not built:** previews of the templates, and removing a saved template from
  the pane (`page.remove_template` does it). Spreadsheet is
  available through the existing GridCraft integration when installed.
  Insert Space is
  OneNote's tool: with it in hand, a drag down the page moves every box and every stroke of
  ink that starts below where the drag began down by as far as it went, and a drag up moves
  them up, never past the top of the page; a guide shows the line and the band of room, Esc
  puts the tool down, and one drag is one step of Undo. It moves boxes, as OneNote moves its
  containers: it does not open a gap between two lines inside one box.
- **Insert > Online Video** puts a link to the video at the caret (issue #284): YouTube and
  Vimeo addresses are tidied to their watch page, any other `https` address is kept as it was
  pasted. Nothing is embedded or loaded when the page opens. A link to YouTube, Vimeo or any
  other site's watch page opens in the browser. A link straight to a video file (`https`, ending
  in `.mp4`, `.webm` and the like), and a video file beside the page, open in NoteCraft's player
  over the page instead (issue #548): it reads or fetches nothing until Play is pressed, then
  downloads HTTPS video files to temporary storage using verified TLS (up to 128 MiB, with no
  redirects). FFmpeg plays the pictures and FFplay follows the displayed picture for sound. The
  player has Pause, a position bar, and Open outside NoteCraft. If a download is too large,
  redirects, or cannot be verified, open it outside NoteCraft instead. Desktop only; no player
  settings or preview picture are saved with the page.
  Not checked by the tests: playback with a real FFmpeg (the tests feed the player pictures).
- **View > Immersive Reader** shows the open page as plain reading with text size, line
  spacing and a line focus (issue #299). Boxes are read in the order the page keeps them;
  pictures are named by their description and handwriting is said to be there but not shown.
  **Not built:** reading aloud (no speech service on any platform), reading colours other than
  the theme's, and a per-word focus.
- **Font Colour and Text Highlight Colour** (issue #260) on Home colour the selected words, or
  what is typed next at the caret, with ten text colours and six highlights; Automatic and No
  Colour take them off. The exact `#rrggbb` is kept in both formats as a NoteCraft inline
  `<span style="color: ...; background-color: ...">`; other colour notations from other
  programs (names, `rgb()`) are not read. On screen a colour too faint for the theme is moved
  towards the theme's text colour and a highlight is washed on dark themes; the file keeps the
  chosen value. Not built: More Colors, and colours inside table cells.
- **View > Tabs layout** (issues #268, #33) shows the open notebook's sections as coloured tabs
  over the page. A section group's tab goes into the group with one click, at the section and
  page left open there, with a tab back up (issue #511). A tab dragged along the row is moved
  there (issue #555). View > Page list on the right puts the list of pages on the other side of
  the page (issue #534). The tree stays in the side panel. Not built: a notebook list across
  the top; the tabs are hidden in the narrow phone layout.
- **Unread and author history** are not built. Page version
  history stores snapshots of the page's main file; changes to attached files and drawings
  are not captured by those snapshots. (Tags are: to-do boxes and the other familiar marks,
  stored as plain text in the page.)
- **Sync conflicts** are only detected by name by the checker; there is no merge or resolve UI.
- **Cloud storage** (issue #730) works through the provider's own desktop app: File > New and
  File > Open find the local folders of OneDrive, Google Drive, Dropbox, kDrive, Nextcloud,
  ownCloud and iCloud Drive. Not built: talking to any of these services directly (their web
  APIs or WebDAV), so Android and the browser demo cannot reach a notebook that is only in the
  cloud. On Android, a notebook a sync app keeps in the device's own storage opens with File >
  Open > Browse like any folder. The folder locations are the apps' documented defaults and
  config files, tested with folders laid out the same way, not against every real app on every
  platform.

## Engineering

- **Windows only so far.** The code avoids OS features, but nothing has been built or run on
  macOS or Linux. Treat cross-platform as an unproven claim.
- **Coverage is 87.8% of lines** (measured 2026-10-17); window start-up and `app.rs` are the weakest.
- **Control key file permissions on Windows** rely on the user folder's access rules.
- **Large pages and attachments** are capped but not load tested.
- **Crashes on one Windows PC are unexplained.** A release build was reported to crash several
  times on a Windows machine with AMD graphics. It was not reproduced: about fifteen runs under
  a debugger (empty folders, a restored session, real use) ended in clean exits, and no panic was
  logged. One lead, assumed and not confirmed: NoteCraft takes the graphics library's default
  backends (Vulkan, DirectX 12 and OpenGL), and WordCraft's README documents that also creating
  an OpenGL instance can crash AMD's driver before the window appears. WordCraft's answer is
  DirectX 12 only by default; NoteCraft has not made that change. To rule it in or out, set
  `WGPU_BACKEND` to `dx12` or `vulkan` before starting (the library reads it; checked in its
  source, not tested here). `notecraft.log` in `%APPDATA%\NoteCraft` records a panic with its
  backtrace and the last step reached; see [the README](../README.md#logs).
- **The installer is built but not yet installed, upgraded or removed on a clean machine.** The
  MSI's contents and properties were checked by unpacking it. The Start menu shortcut, the
  finish-page launch box and an uninstall that leaves notebooks alone are unchecked. Builds are
  unsigned, so Windows SmartScreen warns. The release workflow has not run on GitHub.

## Legal and provenance

- **The koala artwork** was generated by the owner with Windows Copilot, a licensed copy run
  locally on the developer machine. The owner states its terms allow using and distributing
  the output; that was not independently checked. It is outside the project's licence. See
  `ATTRIBUTION.md`.
- **The licence is MIT OR Apache-2.0** for the code (the siblings' choice, taken 2026-10-17).
  The artwork above is outside it, and no audit of the dependencies' licences has been run.
- **Clean room:** the `.one` format work uses only Microsoft's published specifications and
  files the owner owns. No Microsoft code or text is copied.
