# Add pictures and files

Drag a file from your file manager onto an open page. NoteCraft asks what to do with it, the
way you are used to:

- **Insert the picture** (or the video, or the recording, depending on the file): a copy goes
  into the page's `assets` folder and the page links to it with a relative path. The notebook
  carries it everywhere.
- **Attach the file**: the same copy, shown as a link rather than a picture.
- **Link to the file where it is**: nothing is copied. The page gets a `file:` link to the
  original. The link breaks if the file moves.

**Insert**, then **Picture** or **File** in the ribbon opens a file picker. **File Printout** opens
the same kind of picker and inserts a PDF or Office document as one picture per page.

## Where they go

```text
project-x/
  index.html
  assets/
    diagram.png
    budget.xlsx
```

Names are made safe: no path parts, only letters, digits, `.`, `-` and `_`, at most 80
characters, never a name Windows reserves. Two files never share a name, ignoring case, so
`pic.png` and a second `pic.png` become `pic.png` and `pic-2.png`. A file over 512 MB is
refused.

Anything you drop into an `assets` folder yourself is an attachment too; NoteCraft lists what it
finds under the page.


## Pasting from another app

Copying a table out of another note taking app and pasting it here keeps the table: the
clipboard carries the rows as text with a tab between cells, and NoteCraft turns that back
into a grid. If the richer HTML flavour reaches it, that is used instead, which keeps the
marks inside the cells. Several lines without tabs become several paragraphs.

Pasting a **picture** from the clipboard is not built: the window's toolkit hands over text
only, so NoteCraft never sees the picture flavour. Drag the file onto the page, or save it
and use **Insert**. [docs/gaps.md](../gaps.md) says what it would take.

## Printouts

Every page of a PDF or Office document is rendered to a picture on the page, while the original
file is kept as an attachment. PDF rendering is built into NoteCraft through the native Rust
renderer. LibreOffice is still needed to convert Office documents to an intermediate PDF. If a
renderer is unavailable, NoteCraft reports the problem and does not insert a partial printout.

## Print to NoteCraft

Any program can send a document into NoteCraft by printing it (issue #818), as with OneNote's
printer. **File > Options > Send to NoteCraft** adds the printer:

- **Windows**: **Add the Send to NoteCraft printer** adds a printer named Send to NoteCraft,
  after Windows asks for administrator permission. It uses the Microsoft Print To PDF driver
  that comes with Windows and writes each job into NoteCraft's print folder. When something is
  printed to it, NoteCraft starts if it is not running.
- **macOS**: **Add Send to NoteCraft to the PDF menu** puts Send to NoteCraft in the PDF menu at
  the bottom of every program's Print dialog. Choosing it opens NoteCraft.
- **Linux**: the deb and rpm packages add a CUPS printer named Send to NoteCraft when they
  install. Sign out and back in to enable automatic startup; until then, open NoteCraft
  manually to pick up incoming prints. For other builds, **Add the Send to NoteCraft printer** adds it, after an
  administrator password. When something is printed to it, NoteCraft starts if it is not running.
  If you use a custom `XDG_CONFIG_HOME`, set it for the user session so the printer and
  NoteCraft use the same folder.

Behind each is the print folder, a folder named `send-to-notecraft` beside the settings file.
Options names it and opens it. A PDF saved there by hand comes in the same way. Once the file is
complete, NoteCraft takes it in, makes a printout of each page, and removes the file.

**Print to NoteCraft** in the same place says where the printout goes:

- **Always ask where to send**, the default. **Select Location in NoteCraft** lists the
  notebooks, sections and pages, and its search box finds them by title. A section gets a new
  page, titled with the document's title. A page gets the printout added below what it holds.
  **Cancel** throws the print away.
- **To current page**: the page that is open, where the cursor is.
- **To new page in current section**: a new page in the section that is open.
- A section: a new page in that section every time.

A printed document is its pages: the PDF is not attached to the page. NoteCraft shows the page
when the printout is on it. If the printout cannot be made, the PDF is kept in the print folder's
`not-sent` folder, and NoteCraft says why. A print that arrives while NoteCraft cannot start is
taken in at the next start. The web and Android builds cannot print to NoteCraft, and Options says
so.

## Pin a picture or printout behind the page

Right-click a picture or any page of a printout and choose **Set Picture as Background**.
If it shares a box with other content, choose **Take out of box** first. Pinning keeps
the picture or the whole printout where it was and leaves the paper above it available
for writing and drawing.

To move or resize it again, right-click the background and choose **Set Picture as Background**
again. You can also open the page menu from the keyboard with Shift+F10 and choose
**Make [name] editable**. The pin is saved with the note in HTML and CMGFM.
