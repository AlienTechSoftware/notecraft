# Write a page

Click a page in the tree and it opens. Click anywhere on the page and the caret lands where you
clicked. Type.

The page shows headings, bold, links, and list bullets as they will be read. Type `**bold**` for
bold or `` `code` `` for inline code in either HTML or CMGFM. Once you close the marks, the editor
formats the words inside them and resumes the surrounding style.

## Links

A link is the words in square brackets, then the target in round brackets:

```text
Read [the plan](../plan/) first.
```

The target is a web address, a file beside the page
(`assets/notes.pdf`), or another page or folder of the notebook by relative path:
`../other-page/` is the page next door, `../../` is the section group above. Click a link to
follow it: a page opens in the window, a file opens in the program your system has for it, a
web address opens in the browser. While the caret is in the line, hold Ctrl (Cmd on a Mac)
and click, so a plain click can still place the caret. A link never reaches outside the
notebooks folder.

Use **Insert > Link** or Ctrl+K (Cmd+K on Mac) to enter an address or find a page by name.
You can use it immediately on a new note. The link goes below the generated date.

## Paste Markdown

Many tools put Markdown on the clipboard as plain text, such as the copy button of a chat
assistant. When the text has headings, lists, quotes, code fences or tables, Ctrl+V reads it
as Markdown: `## Steps` becomes a heading, `- milk` a bullet and a fenced block a code block.
A list keeps its levels whatever indent it uses: two spaces, three, four or a tab.

Text with no such marks still comes in one paragraph a line. On its own, a line that starts
with `# ` is taken for a heading only when a blank line follows it, so a shell prompt or a code
comment stays as it is. A Python prompt keeps its `>>>`. Rows with tabs between or after their
cells come in as a table. With the caret in a table, they fill its cells from that one on, and the
table grows if they do not fit. To paste the words exactly as they are, use **Paste > Keep text
only** or Ctrl+Shift+V (Cmd+Shift+V on a Mac).

## Keys

| Key | What it does |
|---|---|
| Enter | Splits the line at the caret. At the start of a line it pushes the line down. At the end of a heading it starts an ordinary paragraph. On an empty list item it ends the list |
| Backspace at the start of a line | Joins the line to the one above |
| Tab, Shift+Tab | More or less indent on a list item |
| Up, Down | Move to the line above or below |
| Escape | Leave the line |
| Ctrl+S | Save now (the page saves itself about a second after you stop typing anyway) |

## The ribbon

**Home** has the marks and the blocks: bold, italic, strikethrough, code, a link, bullets,
numbering, indent, quote and clear formatting; a Styles gallery for Heading 1 to 6, Page Title,
Citation, Quote, Code and Normal; and the Tags gallery ([tag a line](tag-a-line.md)).

**Insert** has tables, pictures, files, links, equations, diagrams and today's date.

**View** has full page, search, rule lines, zoom, the theme and the page source.

A style or a tag you ask for twice turns itself off again, as it does elsewhere.

## List styles

Open **Home > Bullets** or **Home > Numbering** to choose a marker, such as a square bullet
or Roman numerals. The choice applies to the current item or to the items you select.
Press Enter at the end of an item to continue with its style and indentation. A bullet at
the same indentation ends a numbered sequence. Nesting a bullet leaves the parent
sequence intact. HTML and CMGFM both save the chosen style.

## Font controls

Use **Home** to format the words you select. The editor saves the same formatting in
HTML and CMGFM. These controls are available for the current note.

| Control | What it changes |
|---|---|
| Font name | Apply an installed desktop font family. When a family is missing, NoteCraft reports it and draws with a fallback. |
| Font size | Use one of these sizes in points: 8, 9, 10, 11, 12, 14, 16, 18, 20, 22, 24, 26, 28, 36, 48, or 72. |
| Font Colour and Text Highlight Colour | Set the color of the words and of the highlight behind them independently. Automatic and No Colour clear the corresponding color. |
| Emphasis and scripts | Apply bold, italic, underline, strikethrough, subscript, or superscript. |

Changing the font size keeps other marks, such as bold, and leaves unselected words alone.
The size and font name selectors support selections within a paragraph and across paragraphs
when the editor can map the selected words. At a plain caret, the chosen formatting applies
to the next text you type. Undo and Redo include these edits.

The selectors show the explicit value, **Default** when it is inherited, or **Mixed** when
selected words have different values. Type a size and press Enter or leave the field to apply
it. Escape cancels an entry. Unsupported entries, including fractional sizes, revert.

Font family selection uses regular installed desktop faces. Browser access to installed
fonts and loading bold and italic faces remain open work. Some table-cell, raw-markup and
ambiguous selections have limits. See [known limits](../gaps.md) for details.

## Equations

Insert, then **Equation**, or type TeX between dollar signs: `$E = mc^2$` inline, or a block
between `$$` lines. NoteCraft draws it itself, in real maths fonts: fractions, roots, sums,
integrals, matrices, cases, accents and the rest. Anything it cannot read stays visible as text
rather than disappearing. See [Write equations](write-equations.md).

## The page source

The page's files are one click away: the **`< >`** button beside the page, or **View**, then
**Source**. The code view lists every file the page owns and shows the one you pick. The page file's
body can be typed in, and the page is drawn again from it when you close the view. See
[Look inside a page](look-inside-a-page.md).

Use it for anything the editor does not do yet: raw HTML, a Mermaid diagram, a table you would
rather type than click.

## What a page is on disk

An HTML page:

```html
<h1>Project X</h1>
<p>Kickoff notes for the <b>first release</b>.</p>
<ul><li>Ship the folder format</li></ul>
```

The same page as CommonMark:

```markdown
# Project X

Kickoff notes for the **first release**.

- Ship the folder format
```

Both carry their metadata with them: the Markdown page in front matter, the HTML page in
`<meta name="notecraft:...">` tags. [Choose the page format](choose-the-page-format.md) explains
which one a new page gets.

## One limit worth knowing

A page whose HTML holds markup the editor cannot model yet (a `<div>` from a paste, say) is
shown but not written on, and says so, so that editing it cannot quietly throw that markup away.
Open its source and the whole file is yours.
