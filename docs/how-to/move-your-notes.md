# Move your notes in

NoteCraft imports the section files (`.one`) the Office note taking app writes on Windows,
both the desktop app's own files and the ones downloaded from OneDrive or written by
OneNote for Windows 10. It
reads them, never changes them, and writes a tree of plain folders. Import only: exporting back
to `.one` is not planned, and your notes are already plain files you can copy.

## Quick start

In the desktop window, open **File**, **Open**, then **Import notebook folder** for a
notebook's folder of OneNote `.one` section files. Use **Import File** for one section, the
notebook's `Open Notebook.onetoc2`, or a `.onepkg` package. The source is never changed.
**Open notebooks folder** opens NoteCraft notebooks; it does not convert OneNote sections.

The chosen folder becomes one new notebook of the same name (`Name (2)` if you already have
one), its subfolders become section groups, and each `.one` file a section with its pages,
sub-pages, pictures and attached files. NoteCraft's own reader does this, the same one as the
command line below. OneNote's `OneNote_RecycleBin` folder of deleted sections is left out, and
of several backup copies of a section only the newest comes in.

Sections the native reader cannot read are listed with their reasons in `import-errors.txt`
inside the imported notebook. Readable sections still import. If no section can be imported,
no notebook is created and the error names the files and explains why. Open unreadable sections
in OneNote and save each as a `.one` section before retrying; unlock password-protected sections
first. A notebook or section group is made only when a section arrives in it, so nothing empty
appears. The imported notebook opens when the import ends. Each import creates a new notebook
under the destination folder; existing notebooks stay intact.

The built-in command-line importer is also available:

```text
notecraft-cli import onenote --dry-run          show what would be imported
notecraft-cli import onenote                    import everything it finds
notecraft-cli import onenote D:\my\backups --to D:\NoteCraft --format cmgfm
```

With no source, on Windows it looks in the desktop app's backup folder:

```text
%LOCALAPPDATA%\Microsoft\OneNote\16.0\Backup\
```

Anywhere else, give it a folder of `.one` files. It searches all the way down. One `.one` file
works too.

## What you get

- The first folder under the source becomes a **notebook**. Folders below it become **section
  groups**. Each `.one` file becomes a **section**.
- Each page becomes a **page folder**. A sub-page becomes a folder inside its page, so a
  sub-page of a sub-page of a sub-page is three folders deep. The file format stops at three
  levels; NoteCraft does not stop there, it just has nothing deeper to import.
- Text keeps bold, italic, strikethrough and links. Bullet and numbered lists keep their depth.
  Tables become tables. Pictures and attached files are stored in the page's `assets` folder and
  linked by a relative path.
- A page whose text mostly reads right to left is marked as a right to left page. Names and text
  in Arabic, Hebrew, Persian and Urdu come through as they are.
- `--format html` (the default) or `--format cmgfm` chooses what every page is written as.

## Options

| Option | What it does |
|---|---|
| `--to FOLDER` | The notebooks folder to write into. Default: `--notebooks`, then the usual one. |
| `--format html\|cmgfm` | The page format to write. Default `html`. |
| `--all-versions` | The backup folder keeps many dated copies of each section. By default only the newest is imported. This adds the older ones, named with their date. |
| `--existing skip\|keep\|replace` | When a section is already in the destination. `skip` (default) leaves it, so running twice changes nothing. `keep` imports beside it. `replace` deletes it and imports again. |
| `--only WORD` | Only notebooks, groups or sections whose name contains the word. Repeat it for more. |
| `--dry-run` | Plan and report, write nothing. |

The command ends with a report: how many sections, pages, sub-pages, pictures, files and tables
were imported, what was left out and why, and what could not be carried over.

## What does not come across

- **Password protected sections.** They are encrypted. They are skipped and counted.
- **Ink.** Handwriting is not read yet.
- **Underline.** Neither page format has an underline mark here. The words stay.
- **Equations.** The file marks a run as math but keeps no structure, so it arrives as text.
- **Pictures that were never stored.** Some pictures were only ever in the cloud, and the backup
  does not hold their bytes. They are counted in the report, not invented.
- **Windows metafile and TIFF pictures.** A browser cannot show them. They are kept as files.
- **Section order.** It lives in the notebook's table of contents (`.onetoc2`), which the
  inspected backups do not contain. Sections come in by name. Notebook colors are read from
  `.onetoc2` when present; section colors are read from the TOC or section metadata.
  Imported colors map to NoteCraft's named palette, so exact shades may differ.
- **Page layout.** A page is a free canvas of boxes. Boxes come in as blocks in reading order.
- **Tags, creation dates and authors.** Not read yet.

## Obsidian vaults

An Obsidian vault is a folder of `.md` notes. In the window, open **File**, **Open**, then
**Import Obsidian vault** and choose the vault's folder. The vault becomes a new notebook,
named `Name (2)` if you already have one of that name, and it opens when the import ends. The
page format is the one in the **New pages** box. The command line does the same:

```text
notecraft-cli import obsidian D:\Notes\MyVault --dry-run     show what would be imported
notecraft-cli import obsidian D:\Notes\MyVault --format cmgfm
```

The vault becomes one notebook, named after its folder (`--notebook NAME` names it something
else). A folder of notes becomes a section, and a folder of folders a section group. Notes that
sit directly in a folder that also has folders, or at the top of the vault, go in a section named
Notes. Each note becomes a page, titled with its file name. The vault is only read.

- `[[Note]]`, `[[Note|text]]` and `[[Note#Heading]]` become links to the other page, which open it
  in the window. A link with a folder path that is no longer in the vault, because the folders
  were moved or renamed, goes to the note of that name whose folders match the most of the
  path, then the one nearest the top of the vault. This is NoteCraft's rule, not taken from
  Obsidian. A link to a note that is not in the vault becomes plain text, and the report counts
  it. `[[#Heading]]` inside a page becomes plain text.
- `![[picture.png]]`, `![[picture.png|300]]` and a standard Markdown picture with a relative
  path copy the picture into the page's `assets` folder. A file is found the way Obsidian finds it: next to the note, from
  the top of the vault, then by name anywhere in it. Other files a note embeds or links to,
  such as a PDF, are copied the same way. A file that is not in the vault stays on the page as
  the note wrote it, and is listed in `missing-files.txt` in the new notebook's folder, under
  the note that names it.
- `![[Note]]` becomes a link to that page; the other note is not copied into this one.
- `==text==` becomes highlighted text. A callout keeps its title and body as quotes.
- Code, fenced or inline, is kept exactly as written.
- `--to`, `--format`, `--existing`, `--only` and `--dry-run` work as above. `--existing` is about
  the whole notebook.

Left out: the front matter (the properties block at the top of a note, tags and aliases
included), `%%comments%%`, block ids (`^id`), the `.obsidian` and `.trash` folders and any other
hidden folder, and `.canvas` files, which are counted in the report. Files that no note
links to are not copied.

## Keep your backups

Nothing in NoteCraft writes to them. Keep them until you have looked through the result.

The `cache` folder beside `Backup` is a different, undocumented format and is not read. A
notebook that lives only in the cloud may not appear in `Backup` at all.

## How it works, for the curious

`crates/onenote` reads a section file into pages (see [architecture](../architecture.md)).
`crates/import` finds the files, picks the newest copy of each section, turns each page into the
same blocks the editor uses, and asks the store to make the folders. The notes on what real files
look like, and where they differ from the published description, are in
[`docs/research/onenote-file-format/real-files.md`](../research/onenote-file-format/real-files.md).
