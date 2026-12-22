package com.alientechsoftware.notecraft.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.text.TextRange
import com.alientechsoftware.notecraft.engine.Block
import com.alientechsoftware.notecraft.engine.PageBox
import com.alientechsoftware.notecraft.engine.PageDoc
import com.alientechsoftware.notecraft.engine.Span
import com.alientechsoftware.notecraft.engine.TableLook
import com.alientechsoftware.notecraft.engine.SpanEdit

/**
 * A match of Find on Page: characters [range] of block [block]'s words, or of its table cell
 * ([row], [column]; -1 for a line of text).
 */
data class FindHit(val block: Int, val range: IntRange, val row: Int = -1, val column: Int = -1)

/**
 * One open page: its blocks as the view edits them, the boxes they sit in, and what the next
 * save needs (the text the page had, for the store's check). Changes bump [revision]; the view
 * model saves a moment after the last one.
 */
class PageEditor(opened: PageDoc) {
    /**
     * The page as opened, at the path it lives at now: renaming the page (or a folder above
     * it) renames its folder on disk (#1093), and the view model moves this with it, so saves
     * and everything reading the path follow. The blocks and caret are not reopened.
     */
    var doc by mutableStateOf(opened)

    val blocks = mutableStateListOf<Block>().apply {
        addAll(opened.blocks.map(::withTagTakenOut))
        if (opened.editable && none { it.isText }) add(Block.paragraph())
    }

    /** VIEW: the paper (page.paper's ids) and the page's colour, from the page's header. */
    var paper by mutableStateOf("none")
    var pageColor by mutableStateOf<String?>(null)

    /** The alignment line last written, so a save writes it again only when it changed. */
    var lastJustify = ""

    /** The tables' layout line as the page file has it now (page.columns). */
    var lastColumns = ""

    /** How many blocks each box holds, in order; null when the page keeps no boxes in its text. */
    private val boxCounts: MutableList<Int>? = opened.boxes?.map { it.blocks }?.toMutableList()?.also { counts ->
        // The empty line put on a page with no text to type in belongs to the last box, so the
        // boxes still hold every block and are written back as they were.
        val added = blocks.size - opened.blocks.size
        if (added > 0 && counts.isNotEmpty()) counts[counts.lastIndex] += added
    }

    var expectedBody: String = opened.body
    var title by mutableStateOf(if (opened.hasTitle) opened.title else "")

    /** The title as the page file has it now. */
    var savedTitle = if (opened.hasTitle) opened.title else ""
    var revision by mutableIntStateOf(0)
        private set
    var savedRevision = 0

    /** The block with the caret (or the last one that had it, for the ribbon), or -1. */
    var focused by mutableIntStateOf(-1)

    /** Whether the caret is in the page's text now: the ribbon's commands work only then. */
    var caretIn by mutableStateOf(false)

    /** Whether the caret is in a table's cell now: the box shows its edge, the text commands don't apply. */
    var cellIn by mutableStateOf(false)

    /** The caret or the selected characters in the focused block. Moving it drops [typingLook]. */
    var selection: TextRange
        get() = selectionNow
        set(value) {
            if (value != selectionNow) typingLook = null
            selectionNow = value
        }
    private var selectionNow by mutableStateOf(TextRange.Zero)

    /**
     * The look picked on the toolbar with nothing selected and the caret outside a word (bold
     * on, a colour...): the next characters typed at the caret take it. Null when none is set.
     */
    private var typingLook by mutableStateOf<Span?>(null)
    private var typingBlock = -1

    /** Where the caret goes when a block is made or joined: block index and character. */
    var pendingFocus by mutableStateOf<Pair<Int, Int>?>(null)

    val editable get() = doc.editable
    val dirty get() = revision != savedRevision

    /**
     * The page as it was before a change: its blocks, how many of them each box held, and a title
     * the change set ([TitleStep]), to set back with it.
     */
    private class Snapshot(val blocks: List<Block>, val counts: List<Int>?, val title: TitleStep? = null)

    /** Undoing the step sets the title back to [restore], if it is still [expect]: one typed since is kept. */
    private data class TitleStep(val expect: String, val restore: String) {
        fun reversed() = TitleStep(restore, expect)
    }

    private fun snapshot(title: TitleStep? = null) = Snapshot(blocks.toList(), boxCounts?.toList(), title)

    private val undo = ArrayDeque<Snapshot>()
    private val redo = ArrayDeque<Snapshot>()
    private var lastUndoMark = 0L

    fun canUndo() = undo.isNotEmpty()
    fun canRedo() = redo.isNotEmpty()

    /** Remembers the blocks before a change; typing within a moment counts as one step. */
    private fun remember(group: Boolean) {
        val now = System.currentTimeMillis()
        if (group && now - lastUndoMark < 1000 && undo.isNotEmpty()) return
        lastUndoMark = if (group) now else 0L
        undo.addLast(snapshot())
        if (undo.size > 200) undo.removeFirst()
        redo.clear()
    }

    private fun changed() {
        revision++
    }

    fun undo() {
        val previous = undo.removeLastOrNull() ?: return
        // The next thing typed is a step of its own, not part of the typing before the Undo.
        lastUndoMark = 0L
        redo.addLast(snapshot(previous.title?.reversed()))
        restore(previous)
    }

    fun redo() {
        val next = redo.removeLastOrNull() ?: return
        lastUndoMark = 0L
        undo.addLast(snapshot(next.title?.reversed()))
        restore(next)
    }

    private fun restore(to: Snapshot) {
        // Undo takes back words, not ink: whether the page names its ink follows the ink as it
        // is now, whatever the words were then.
        val inked = blocks.any { it.isInk }
        blocks.clear()
        blocks.addAll(to.blocks)
        to.title?.let { if (title == it.expect) title = it.restore }
        // Each box gets back the blocks it held, so a line doesn't move to the box before it.
        val counts = boxCounts
        if (counts != null && to.counts != null) {
            counts.clear()
            counts.addAll(to.counts)
        }
        nameInk(inked)
        focused = focused.coerceAtMost(blocks.size - 1)
        // The caret's cell stays the menu's target while the table still has it.
        tableCell = tableCell?.takeIf { (i, r, col) -> blocks.getOrNull(i)?.kind == "table" && TableEdit.cell(blocks[i], r, col) != null }
        if (tableCell == null) cellIn = false
        pictureBar = null
        changed()
    }

    /** The boxes as a save writes them: each holds its blocks, less the empty lines left out ([savedPlaces]). */
    fun boxes(): List<PageBox>? {
        val counts = boxCounts?.toMutableList() ?: return null
        val original = doc.boxes ?: return null
        val places = savedPlaces()
        for (i in blocks.indices) if (places[i] < 0) boxOf(i)?.let { b -> counts[b] = (counts[b] - 1).coerceAtLeast(0) }
        return original.mapIndexed { i, b -> b.copy(blocks = counts.getOrElse(i) { 0 }) }
    }

    /**
     * Where each block lands among the blocks a save writes and the page reads back, or -1. An
     * empty line (a paragraph or quote with nothing in it, or only spaces) is written but not read
     * back as a block, so a save leaves it out, and the alignment and table looks, which go by
     * position, are numbered without it: a centred line or a coloured table after an empty line
     * keeps its look when the page is opened again.
     */
    private fun savedPlaces(): IntArray {
        var next = 0
        return IntArray(blocks.size) { i -> if (emptyLine(blocks[i])) -1 else next++ }
    }

    private fun emptyLine(b: Block): Boolean {
        if ((b.kind != "paragraph" && b.kind != "quote") || b.tag != null || b.emoji.isNotEmpty()) return false
        if (b.spans.all { it.text.isEmpty() && it.image == null }) return true
        // Only spaces, with no marks on them, read back as no line too; but a quote of them in
        // CMGFM is read back (`> ` starts a quote).
        return !(b.kind == "quote" && doc.format == "cmgfm") && b.spans.all { it.copy(text = "") == BARE && it.text.all(Char::isWhitespace) }
    }

    /** Adds [by] blocks to box [box]'s count (nothing when the page keeps no boxes). */
    private fun countIn(box: Int?, by: Int) {
        val counts = boxCounts ?: return
        if (box != null && box in counts.indices) counts[box] = (counts[box] + by).coerceAtLeast(0)
    }

    private fun boxOf(index: Int): Int? {
        val counts = boxCounts ?: return null
        var end = 0
        for ((i, n) in counts.withIndex()) {
            end += n
            if (index < end) return i
        }
        return counts.lastIndex.takeIf { it >= 0 }
    }

    /** Find on Page: the words looked for, or null while the find bar is closed. */
    var find by mutableStateOf<String?>(null)

    /** Which of the matches is the current one. */
    var findAt by mutableIntStateOf(0)

    /**
     * Where [find] occurs in the page's lines and tables, in reading order (a table's cells row by
     * row, the cells a merge covers left out, as they aren't shown).
     */
    fun findHits(): List<FindHit> {
        val query = find?.trim()?.takeIf { it.isNotEmpty() } ?: return emptyList()
        val date = dateBlock()
        return blocks.flatMapIndexed { i, b ->
            when {
                i == date -> emptyList()
                b.isText -> SpanEdit.occurrences(b.plainText, query).map { FindHit(i, it) }
                // A table too large to show has no cells shown to find words in.
                b.kind == "table" && !TableEdit.tooLargeToShow(b) -> {
                    val grid = TableEdit.grid(b)
                    (b.look ?: TableLook()).places(grid.size, grid.firstOrNull()?.size ?: 0).flatMap { p ->
                        val cell = grid.getOrNull(p.row)?.getOrNull(p.column).orEmpty()
                        SpanEdit.occurrences(text(cell), query).map { FindHit(i, it, p.row, p.column) }
                    }
                }
                else -> emptyList()
            }
        }
    }

    /** The page's ink, loaded after the page by the view model. */
    var ink by mutableStateOf<InkLayer?>(null)

    /** How wide the page view is at its own size, in points (0 until it is shown), for Send > PDF. */
    var pageWidth = 0f

    /**
     * Whether the page's words name its ink (`ink.svg`), as the desktop writes them: added at the
     * end when the page is drawn on, taken out when it is rubbed clean, so the folder and the page
     * agree. Not an undo step of the text: it follows the ink.
     */
    fun nameInk(has: Boolean) {
        val at = blocks.indexOfFirst { it.isInk }
        if (has && at < 0) {
            blocks.add(Block("image", src = INK_FILE, alt = "Ink"))
            boxCounts?.let { if (it.isNotEmpty()) it[it.lastIndex]++ }
            changed()
        } else if (!has && at >= 0) {
            val box = boxOf(at)
            blocks.removeAt(at)
            box?.let { b -> boxCounts?.let { if (it[b] > 0) it[b]-- } }
            changed()
        }
    }

    /** The block's words changed in the view; [caret] is where the field put the caret (-1: unknown). */
    fun editText(index: Int, newText: String, caret: Int = -1) {
        val block = blocks.getOrNull(index) ?: return
        val old = block.plainText
        if (old == newText) return
        remember(group = true)
        val look = typingLook?.takeIf { typingBlock == index }
        typingLook = null
        blocks[index] = block.copy(spans = SpanEdit.applyEdit(block.spans, old, newText, look, caret))
        changed()
    }

    /** Enter at [at]: the block splits there; a new list item keeps its list, an empty one ends it. */
    fun split(index: Int, at: Int) {
        val block = blocks.getOrNull(index) ?: return
        remember(group = false)
        if (block.kind == "item" && block.plainText.isEmpty()) {
            // Enter on an empty item leaves the list, as editors do.
            blocks[index] = Block.paragraph()
            pendingFocus = index to 0
            changed()
            return
        }
        val (a, b) = SpanEdit.splitAt(block.spans, at)
        val next = when (block.kind) {
            "item" -> block.copy(spans = b, task = block.task?.let { false }, number = if (block.ordered) block.number + 1 else block.number)
            // A heading's next line is ordinary text.
            "heading" -> Block("paragraph", spans = b)
            else -> block.copy(spans = b)
        }
        blocks[index] = block.copy(spans = a)
        blocks.add(index + 1, next)
        countIn(boxOf(index), 1)
        renumberLists()
        pendingFocus = index + 1 to 0
        changed()
    }

    /** Backspace at the start of a block: an item becomes text, text joins the line before. */
    fun joinBackward(index: Int) {
        val block = blocks.getOrNull(index) ?: return
        if (block.tag != null) {
            // The tag goes first, as its symbol is the first thing on the line.
            remember(group = false)
            blocks[index] = block.copy(tag = null)
            changed()
            return
        }
        if (block.kind == "item" || block.kind == "heading" || block.kind == "quote") {
            remember(group = false)
            blocks[index] = Block("paragraph", spans = block.spans)
            renumberLists()
            pendingFocus = index to 0
            changed()
            return
        }
        val previousIndex = index - 1
        val previous = blocks.getOrNull(previousIndex) ?: return
        if (!previous.isText) return
        remember(group = false)
        val caret = previous.plainText.length
        blocks[previousIndex] = previous.copy(spans = SpanEdit.normalize(previous.spans + block.spans))
        blocks.removeAt(index)
        countIn(boxOf(index), -1)
        pendingFocus = previousIndex to caret
        changed()
    }

    /**
     * Toggles a mark on the selection of the focused block; with nothing selected, on the word
     * the caret is in, or else on what is typed next.
     */
    fun toggleMark(mark: SpanEdit.Mark) {
        cellTarget()?.let { cell ->
            val spans = cellSpans(cell) ?: return
            val (start, end) = cellRange(spans) ?: run {
                val look = cellLookAtCaret(cell, spans)
                cellTyping = cell to SpanEdit.set(look, mark, !SpanEdit.has(look, mark))
                return
            }
            setCellSpans(cell, SpanEdit.toggle(spans, start, end, mark))
            return
        }
        val index = focused
        val block = blocks.getOrNull(index)?.takeIf { it.isText } ?: return
        val (start, end) = range(block) ?: run {
            val look = lookAtCaret(block)
            setTypingLook(index, SpanEdit.set(look, mark, !SpanEdit.has(look, mark)))
            return
        }
        remember(group = false)
        blocks[index] = block.copy(spans = SpanEdit.toggle(block.spans, start, end, mark))
        changed()
    }

    fun markActive(mark: SpanEdit.Mark): Boolean {
        cellTarget()?.let { cell ->
            val spans = cellSpans(cell) ?: return false
            cellPendingLook(cell)?.let { return SpanEdit.has(it, mark) }
            return SpanEdit.active(spans, cellSelection.min, cellSelection.max, mark)
        }
        val block = blocks.getOrNull(focused)?.takeIf { it.isText } ?: return false
        pendingLook()?.let { return SpanEdit.has(it, mark) }
        return SpanEdit.active(block.spans, selection.min, selection.max, mark)
    }

    /** The typing look, while the caret stays where it was picked. */
    private fun pendingLook(): Span? = typingLook?.takeIf { typingBlock == focused && selection.collapsed }

    /** What the next character typed at the caret would look like. */
    private fun lookAtCaret(block: Block): Span =
        (pendingLook() ?: SpanEdit.at(block.spans, selection.min, selection.max) ?: Span("")).copy(text = "", image = null, link = null)

    private fun setTypingLook(index: Int, look: Span) {
        typingBlock = index
        typingLook = look
    }

    /** Turns the focused block into a list item ([ordered], or a to-do when [task]), or back into text. */
    fun toggleList(ordered: Boolean, task: Boolean) {
        val index = focused
        val block = blocks.getOrNull(index)?.takeIf { it.isText } ?: return
        remember(group = false)
        val isSame = block.kind == "item" && (if (task) block.task != null else block.task == null && block.ordered == ordered)
        blocks[index] = if (isSame) {
            Block("paragraph", spans = block.spans, tag = block.tag)
        } else {
            Block("item", spans = block.spans, ordered = ordered && !task, task = if (task) false else null, depth = block.depth, number = if (ordered) 1 else 0, tag = block.tag)
        }
        renumberLists()
        changed()
    }

    /** Ticks or clears a to-do item (not on a page that can't be edited). */
    fun toggleTask(index: Int) {
        if (!editable) return
        val block = blocks.getOrNull(index) ?: return
        val task = block.task ?: return
        remember(group = false)
        blocks[index] = block.copy(task = !task)
        changed()
    }

    fun indent(by: Int) {
        val index = focused
        val block = blocks.getOrNull(index)?.takeIf { it.kind == "item" } ?: return
        remember(group = false)
        blocks[index] = block.copy(depth = (block.depth + by).coerceIn(0, 8))
        renumberLists()
        changed()
    }

    /** Makes the focused block a heading of [level], or ordinary text for 0. */
    fun setStyle(level: Int) {
        val index = focused
        val block = blocks.getOrNull(index)?.takeIf { it.isText } ?: return
        remember(group = false)
        blocks[index] = if (level == 0) Block("paragraph", spans = block.spans) else Block("heading", spans = block.spans, level = level)
        changed()
    }

    fun styleOfFocused(): Int = blocks.getOrNull(focused)?.let { if (it.kind == "heading") it.level else 0 } ?: 0

    /** Numbered items count up within each run at the same depth, as the writers expect. */
    private fun renumberLists() {
        val counters = IntArray(9)
        for (i in blocks.indices) {
            val b = blocks[i]
            if (b.kind != "item") {
                counters.fill(0)
                continue
            }
            val d = b.depth.coerceIn(0, 8)
            for (deeper in d + 1..8) counters[deeper] = 0
            if (b.ordered) {
                counters[d]++
                if (b.number != counters[d]) blocks[i] = b.copy(number = counters[d])
            } else {
                counters[d] = 0
            }
        }
    }

    /** A plain paragraph at the end, for a tap below the last block. */
    /**
     * A quick note's start: the caret on the first line under the date (made when there is none),
     * that line a to-do when [task]. Gives the line.
     */
    fun startBody(task: Boolean): Int {
        val date = dateBlock()
        val first = blocks.indices.firstOrNull { it != date && blocks[it].isText } ?: appendParagraph()
        focused = first
        if (task && blocks[first].task == null) toggleList(ordered = false, task = true)
        pendingFocus = first to blocks[first].plainText.length
        return first
    }

    fun appendParagraph(): Int {
        remember(group = false)
        blocks.add(Block.paragraph())
        boxCounts?.let { if (it.isNotEmpty()) it[it.size - 1]++ }
        changed()
        return blocks.lastIndex
    }

    // ---- HOME and INSERT on the caret's line ----

    /**
     * The characters the toolbar changes: the selection, or with nothing selected the word the
     * caret is in; null when the caret is outside a word (the toolbar then sets the typing look).
     */
    private fun range(block: Block): Pair<Int, Int>? =
        if (selection.collapsed) SpanEdit.wordAround(block.plainText, selection.min) else selection.min to selection.max

    /** Changes the selected words' look: font, size, colour or highlight (see [toggleMark]). */
    fun setSpan(change: (Span) -> Span) {
        cellTarget()?.let { cell ->
            val spans = cellSpans(cell) ?: return
            val (start, end) = cellRange(spans) ?: run {
                cellTyping = cell to change(cellLookAtCaret(cell, spans)).copy(text = "")
                return
            }
            if (start != end) setCellSpans(cell, SpanEdit.apply(spans, start, end, change))
            return
        }
        val index = focused
        val block = blocks.getOrNull(index)?.takeIf { it.isText } ?: return
        val (start, end) = range(block) ?: run {
            setTypingLook(index, change(lookAtCaret(block)).copy(text = ""))
            return
        }
        if (start == end) return
        remember(group = false)
        blocks[index] = block.copy(spans = SpanEdit.apply(block.spans, start, end, change))
        changed()
    }

    /** The look of the words at the caret, for the ribbon's fields. */
    fun spanAtCaret(): Span? {
        cellTarget()?.let { cell ->
            val spans = cellSpans(cell) ?: return null
            cellPendingLook(cell)?.let { return it }
            return SpanEdit.at(spans, cellSelection.min, cellSelection.max)
        }
        val block = blocks.getOrNull(focused)?.takeIf { it.isText } ?: return null
        pendingLook()?.let { return it }
        return SpanEdit.at(block.spans, selection.min, selection.max)
    }

    /** Sets the caret's line (or its table cell) against the left, the centre or the right. */
    fun setAlign(align: String) {
        cellTarget()?.let { (index, row, column) ->
            val table = blocks.getOrNull(index)?.takeIf { it.kind == "table" } ?: return
            val look = (table.look ?: TableLook()).withAlign(listOf(row to column), align.first())
            if (look == table.look || (look.bare && table.look == null)) return
            remember(group = false)
            blocks[index] = table.copy(look = look)
            changed()
            return
        }
        val index = focused
        val block = blocks.getOrNull(index)?.takeIf { it.isText } ?: return
        remember(group = false)
        // Left on a line that had no alignment stays as it was: its words start at the left already.
        blocks[index] = block.copy(mark = if (align == "left" && block.mark !in ALIGNS) block.mark else align)
        changed()
    }

    fun alignOfFocused(): String {
        cellTarget()?.let { (index, row, column) ->
            return when (blocks.getOrNull(index)?.look?.cell(row, column)?.align) {
                'c' -> "center"
                'r' -> "right"
                else -> "left"
            }
        }
        return blocks.getOrNull(focused)?.mark?.takeIf { it in ALIGNS } ?: "left"
    }

    // ---- the same commands in a table cell ----

    /** The caret or the selected characters in the caret's table cell. Moving it drops the cell's typing look. */
    var cellSelection: TextRange
        get() = cellSelectionNow
        set(value) {
            if (value != cellSelectionNow) cellTyping = null
            cellSelectionNow = value
        }
    private var cellSelectionNow by mutableStateOf(TextRange.Zero)

    /** As [typingLook], for a cell: the look the next characters typed there take. */
    private var cellTyping by mutableStateOf<Pair<Triple<Int, Int, Int>, Span>?>(null)

    /** The cell the HOME commands work on: the caret's, while the caret is in a cell. */
    private fun cellTarget(): Triple<Int, Int, Int>? = tableCell?.takeIf { cellIn }

    private fun cellSpans(cell: Triple<Int, Int, Int>): List<Span>? =
        blocks.getOrNull(cell.first)?.takeIf { it.kind == "table" }?.let { TableEdit.cell(it, cell.second, cell.third) }

    private fun setCellSpans(cell: Triple<Int, Int, Int>, spans: List<Span>) {
        val table = blocks.getOrNull(cell.first)?.takeIf { it.kind == "table" } ?: return
        remember(group = false)
        blocks[cell.first] = TableEdit.setCell(table, cell.second, cell.third, SpanEdit.normalize(spans))
        changed()
    }

    private fun cellRange(spans: List<Span>): Pair<Int, Int>? =
        if (cellSelection.collapsed) SpanEdit.wordAround(text(spans), cellSelection.min) else cellSelection.min to cellSelection.max

    private fun cellPendingLook(cell: Triple<Int, Int, Int>): Span? = cellTyping?.takeIf { it.first == cell && cellSelection.collapsed }?.second

    private fun cellLookAtCaret(cell: Triple<Int, Int, Int>, spans: List<Span>): Span =
        (cellPendingLook(cell) ?: SpanEdit.at(spans, cellSelection.min, cellSelection.max) ?: Span("")).copy(text = "", image = null, link = null)

    /** Puts [tag] on the caret's line, or takes it off when the line has it already. */
    fun toggleTag(tag: String) {
        val index = focused
        val block = blocks.getOrNull(index)?.takeIf { it.isText } ?: return
        remember(group = false)
        blocks[index] = block.copy(tag = if (block.tag == tag) null else tag)
        changed()
    }

    /** A link's words in line [block], from [start] to [end], and where it leads. */
    data class LinkRun(val block: Int, val start: Int, val end: Int, val address: String, val text: String)

    /**
     * The tapped link's bar (Open Link, Edit Link, Remove Link and the clipboard), with the
     * link's words' box in window pixels; [select] puts the line's selection where it is told.
     */
    class LinkBar(val run: LinkRun, val bounds: androidx.compose.ui.geometry.Rect, val select: (TextRange) -> Unit)

    var linkBar by mutableStateOf<LinkBar?>(null)

    /** A link tapped on a page that can't be edited, for the page to open. */
    var openRequest by mutableStateOf<String?>(null)

    /** A file tapped on the page: the page asks before it opens it. */
    var openFileAsk by mutableStateOf<String?>(null)

    /** The chosen picture or file (a long press), with the box its bar stands over, in window pixels. */
    class PictureBar(val index: Int, val bounds: androidx.compose.ui.geometry.Rect)

    var pictureBar by mutableStateOf<PictureBar?>(null)

    /** Rotate Image and Alt Text: the picture at [index] with another file or description. */
    fun setPicture(index: Int, src: String? = null, alt: String? = null) {
        val block = blocks.getOrNull(index)?.takeIf { it.kind == "image" } ?: return
        remember(group = false)
        blocks[index] = block.copy(src = src ?: block.src, alt = alt ?: block.alt)
        changed()
    }

    /** A resize handle let go: the picture at [index] is drawn [width] dp wide from now on. */
    fun setPictureWidth(index: Int, width: Double) {
        val block = blocks.getOrNull(index)?.takeIf { it.kind == "image" } ?: return
        remember(group = false)
        blocks[index] = block.copy(width = width)
        changed()
    }

    /** Delete and Cut on a picture or a file: it goes, and the caret to the line before it. */
    fun deletePicture(index: Int) {
        val block = blocks.getOrNull(index) ?: return
        if (block.kind != "image" && block.fileCard == null) return
        remember(group = false)
        removeBlock(index)
        pictureBar = null
        changed()
    }

    /**
     * The link holding character [at] of line [index]: the run of neighbouring spans that lead to
     * the same address (one link can be partly bold), or null where there is no link.
     */
    fun linkAt(index: Int, at: Int): LinkRun? {
        val block = blocks.getOrNull(index)?.takeIf { it.isText } ?: return null
        var pos = 0
        var runStart = 0
        var runLink: String? = null
        for (s in block.spans) {
            if (s.link != runLink) {
                if (runLink != null && at in runStart until pos) return LinkRun(index, runStart, pos, runLink, block.plainText.substring(runStart, pos))
                runStart = pos
                runLink = s.link
            }
            pos += s.text.length
        }
        if (runLink != null && at in runStart until pos) return LinkRun(index, runStart, pos, runLink, block.plainText.substring(runStart, pos))
        return null
    }

    /** Remove Link: the words stay, without the link. */
    fun removeLink(run: LinkRun) {
        val block = blocks.getOrNull(run.block)?.takeIf { it.isText } ?: return
        remember(group = false)
        val (before, middle, after) = SpanEdit.cut(block.spans, run.start, run.end)
        blocks[run.block] = block.copy(spans = SpanEdit.normalize(before + middle.map { it.copy(link = null) } + after))
        pendingFocus = run.block to run.end
        changed()
    }

    /**
     * The characters [start] to [end] of line [index] become [text] (nothing, for Cut), in the
     * look of the first of them but never a link; the caret goes after it.
     */
    fun replaceRange(index: Int, start: Int, end: Int, text: String) {
        val block = blocks.getOrNull(index)?.takeIf { it.isText } ?: return
        remember(group = false)
        val (before, _, after) = SpanEdit.cut(block.spans, start, end)
        val look = (SpanEdit.at(block.spans, start, start) ?: Span("")).copy(text = text, link = null, image = null)
        blocks[index] = block.copy(spans = SpanEdit.normalize(before + listOf(look) + after))
        pendingFocus = index to start + text.length
        changed()
    }

    /**
     * Voice: dictated words go in at the caret (over the selection), with a space before them
     * when they would run on from a word; on the line under the date when no line has the caret.
     */
    fun insertDictated(said: String) {
        val words = said.trim().ifEmpty { return }
        val caretLine = focused.takeIf { blocks.getOrNull(it)?.isText == true }
        val index = caretLine ?: startBody(task = false)
        val line = blocks[index].plainText
        val start = if (caretLine != null) selection.min.coerceIn(0, line.length) else line.length
        val end = if (caretLine != null) selection.max.coerceIn(start, line.length) else line.length
        val lead = if (start > 0 && !line[start - 1].isWhitespace()) " " else ""
        // A space after them too when a word follows, but none before a space or a stop.
        val trail = if (end < line.length && line[end].isLetterOrDigit()) " " else ""
        replaceRange(index, start, end, lead + words + trail)
    }

    /** A link on the selected words, or new words at the caret that link. */
    fun setLink(text: String, address: String) = setLink(focused, selection.min, selection.max, text, address)

    /** Edit Link, and the Link dialog: characters [start] to [end] of line [index] become [text], leading to [address]. */
    fun setLink(index: Int, start: Int, end: Int, text: String, address: String) {
        val block = blocks.getOrNull(index)?.takeIf { it.isText } ?: return
        remember(group = false)
        val words = text.ifBlank { address }
        val (before, _, after) = SpanEdit.cut(block.spans, start, end)
        val look = SpanEdit.at(block.spans, start, start) ?: Span("")
        val link = look.copy(text = words, link = address, image = null)
        blocks[index] = block.copy(spans = SpanEdit.normalize(before + link + after))
        pendingFocus = index to start + words.length
        changed()
    }

    /** The words selected now, to start the Link dialog with. */
    fun selectedText(): String {
        val block = blocks.getOrNull(focused)?.takeIf { it.isText } ?: return ""
        return block.plainText.substring(selection.min.coerceAtMost(block.plainText.length), selection.max.coerceAtMost(block.plainText.length))
    }

    /** INSERT > Pictures: the picture goes after the caret's line (at the end when there is none). */
    fun insertImage(src: String, alt: String) = insertImages(listOf(src to alt))

    /**
     * Pictures, each a (src, alt) pair, after the caret's line in their order, as one step to
     * undo, and the caret on the line after the last.
     */
    fun insertImages(pictures: List<Pair<String, String>>) {
        if (pictures.isEmpty()) return
        remember(group = false)
        val first = if (focused in blocks.indices) focused + 1 else blocks.size
        val box = boxOf((first - 1).coerceAtLeast(0))
        blocks.addAll(first, pictures.map { (src, alt) -> Block("image", src = src, alt = alt) })
        countIn(box, pictures.size)
        val at = first + pictures.size - 1
        if (at == blocks.lastIndex) {
            blocks.add(Block.paragraph())
            countIn(box, 1)
        }
        pendingFocus = at + 1 to 0
        changed()
    }

    /**
     * INSERT > File: the file's card (its icon over its name) after the caret's line, and the caret
     * on the line after it. Gives where the card went.
     */
    fun insertFile(name: String, src: String): Int {
        remember(group = false)
        val at = if (focused in blocks.indices) focused + 1 else blocks.size
        val box = boxOf((at - 1).coerceAtLeast(0))
        blocks.add(at, Block.fileCard(name, src))
        countIn(box, 1)
        if (at == blocks.lastIndex) {
            blocks.add(Block.paragraph())
            countIn(box, 1)
        }
        pendingFocus = at + 1 to 0
        changed()
        return at
    }

    /** The printed-out pages that follow the file's card at [index]; empty when it has none. */
    fun printoutPages(index: Int): IntRange {
        val file = blocks.getOrNull(index)?.fileCard?.src ?: return IntRange.EMPTY
        var end = index
        while (blocks.getOrNull(end + 1)?.printoutOf == file) end++
        return index + 1..end
    }

    /**
     * Printout: a picture of each of the file's [pages] goes after its card (they are already in
     * the page's folder), and the caret after them. An untitled page takes the file's name.
     */
    fun addPrintout(index: Int, pages: Int) {
        val card = blocks.getOrNull(index)?.fileCard ?: return
        if (pages <= 0 || !printoutPages(index).isEmpty()) return
        remember(group = false)
        val box = boxOf(index)
        blocks.addAll(index + 1, (1..pages).map { Block.printoutPage(card.src, it) })
        countIn(box, pages)
        val after = index + pages + 1
        if (blocks.getOrNull(after)?.isText != true) {
            blocks.add(after, Block.paragraph())
            countIn(box, 1)
        }
        if (title.isBlank() && card.name != title) {
            // The title is set with the pages, so Undo takes it back with them.
            undo.lastOrNull()?.let { undo[undo.lastIndex] = Snapshot(it.blocks, it.counts, TitleStep(expect = card.name, restore = title)) }
            title = card.name
        }
        pictureBar = null
        pendingFocus = after to 0
        changed()
    }

    /** Remove Printout: the pictures of the file's pages go; the card and the title stay. */
    fun removePrintout(index: Int) {
        val pages = printoutPages(index)
        if (pages.isEmpty()) return
        remember(group = false)
        // Each picture leaves the box it was in, which need not be the card's.
        val fromBoxes = pages.groupingBy { boxOf(it) }.eachCount()
        repeat(pages.count()) { blocks.removeAt(index + 1) }
        for ((box, n) in fromBoxes) countIn(box, -n)
        changed()
    }

    /** Alt Text on a file: the words its icon stands for. */
    fun setFileAlt(index: Int, alt: String) {
        val block = blocks.getOrNull(index)?.takeIf { it.fileCard != null } ?: return
        remember(group = false)
        blocks[index] = block.copy(spans = listOf(block.spans[0].copy(text = alt)) + block.spans.drop(1))
        changed()
    }

    /**
     * The date line a new page starts with ("Saturday, 17 October 2026, 18:29"), drawn under the
     * title rule; -1 when the page has none.
     */
    fun dateBlock(): Int {
        val first = blocks.firstOrNull() ?: return -1
        return if (first.kind == "paragraph" && DATE_LINE.matches(first.plainText.trim())) 0 else -1
    }

    /** Styles: a heading (h1 to h6), a quote, code, or Normal. */
    fun setBlockStyle(style: String) {
        val index = focused
        val block = blocks.getOrNull(index) ?: return
        if (!block.isText && block.kind != "code") return
        val words = if (block.isText) block.spans else listOf(Span(block.text))
        remember(group = false)
        blocks[index] = when {
            style.startsWith("h") -> Block("heading", spans = words, level = style.drop(1).toIntOrNull()?.coerceIn(1, 6) ?: 1, mark = block.mark, tag = block.tag)
            style == "quote" -> Block("quote", spans = words, mark = block.mark, tag = block.tag)
            style == "code" -> Block("code", text = text(words))
            else -> Block("paragraph", spans = words, mark = block.mark, tag = block.tag)
        }
        renumberLists()
        changed()
    }

    fun blockStyleOfFocused(): String = blocks.getOrNull(focused)?.let {
        when (it.kind) {
            "heading" -> "h${it.level}"
            "quote" -> "quote"
            "code" -> "code"
            else -> "normal"
        }
    } ?: "normal"

    /** A code block's text changed in the view. */
    fun editCode(index: Int, text: String) {
        val block = blocks.getOrNull(index)?.takeIf { it.kind == "code" } ?: return
        if (block.text == text) return
        remember(group = true)
        blocks[index] = block.copy(text = text)
        changed()
    }

    // ---- tables ----

    /** The table cell with the caret, or the last one that had it: block, row (0 is the head), column. */
    var tableCell by mutableStateOf<Triple<Int, Int, Int>?>(null)

    /** A cell to put the caret in (after Insert Table or a table command). */
    var cellFocus by mutableStateOf<Triple<Int, Int, Int>?>(null)

    /** INSERT > Table: a 3 x 3 table after the caret's line, its first cell ready to type in. */
    fun insertTable() {
        remember(group = false)
        val at = if (focused in blocks.indices) focused + 1 else blocks.size
        val box = boxOf((at - 1).coerceAtLeast(0))
        blocks.add(at, TableEdit.create())
        countIn(box, 1)
        if (at == blocks.lastIndex) {
            blocks.add(Block.paragraph())
            countIn(box, 1)
        }
        focused = at
        tableCell = Triple(at, 0, 0)
        cellFocus = tableCell
        changed()
    }

    /** A cell's words changed in the view; [caret] is where the field put the caret (-1: unknown). */
    fun editCell(index: Int, row: Int, column: Int, newText: String, caret: Int = -1) {
        val table = blocks.getOrNull(index)?.takeIf { it.kind == "table" } ?: return
        val spans = TableEdit.cell(table, row, column) ?: return
        val old = text(spans)
        if (old == newText) return
        remember(group = true)
        val look = cellPendingLook(Triple(index, row, column))
        blocks[index] = TableEdit.setCell(table, row, column, SpanEdit.applyEdit(spans, old, newText, look, caret))
        changed()
    }

    /**
     * The table menu, on the cell with the caret: `above`, `below`, `left`, `right` add an empty
     * row or column there; `deleteRow`, `deleteColumn` and `deleteTable` take it away.
     */
    fun tableCommand(command: String) {
        val (index, row, column) = tableCell ?: return
        val table = blocks.getOrNull(index)?.takeIf { it.kind == "table" } ?: return
        val next: Block? = when (command) {
            "above" -> TableEdit.insertRow(table, row, below = false)
            "below" -> TableEdit.insertRow(table, row, below = true)
            "left" -> TableEdit.insertColumn(table, column, right = false)
            "right" -> TableEdit.insertColumn(table, column, right = true)
            "deleteRow" -> TableEdit.deleteRow(table, row)
            "deleteColumn" -> TableEdit.deleteColumn(table, column)
            "deleteTable" -> null
            else -> return
        }
        if (next == table) return
        remember(group = false)
        if (next == null) {
            removeBlock(index)
        } else {
            // The cells' colours and alignments, the widths and the merged cells follow the rows
            // and columns, as the desktop moves them.
            val g = TableEdit.grid(table)
            val look = table.look?.let { l ->
                when (command) {
                    "above" -> l.rowInserted(row.coerceIn(0, g.lastIndex))
                    "below" -> l.rowInserted(row.coerceIn(0, g.lastIndex) + 1)
                    "left" -> l.columnInserted(column.coerceIn(0, g.first().lastIndex), l.widths.getOrNull(column) ?: 120f)
                    "right" -> l.columnInserted(column.coerceIn(0, g.first().lastIndex) + 1, l.widths.getOrNull(column) ?: 120f)
                    "deleteRow" -> l.rowRemoved(row)
                    "deleteColumn" -> l.columnRemoved(column)
                    else -> l
                }
            }
            val kept = look?.takeIf { !it.bare }
            blocks[index] = next.copy(look = kept)
            // The caret stays in its own cell, wherever the new row or column put it; after a
            // delete, in the cell shown where it was (a merged cell's first, when one covers it).
            val cell = when (command) {
                "above" -> Triple(index, row + 1, column)
                "left" -> Triple(index, row, column + 1)
                "deleteRow" -> shownCell(next, kept, row.coerceAtMost(TableEdit.rowCount(next) - 1), column).let { (r, c) -> Triple(index, r, c) }
                "deleteColumn" -> shownCell(next, kept, row, column.coerceAtMost(TableEdit.columnCount(next) - 1)).let { (r, c) -> Triple(index, r, c) }
                else -> Triple(index, row, column)
            }
            tableCell = cell
            cellFocus = cell
        }
        changed()
    }

    /** The cell [table] shows at ([row], [column]) with [look]: the first cell of a merge that covers it. */
    private fun shownCell(table: Block, look: TableLook?, row: Int, column: Int): Pair<Int, Int> {
        val place = (look ?: TableLook()).places(TableEdit.rowCount(table), TableEdit.columnCount(table))
            .firstOrNull { row in it.row until it.row + it.rows && column in it.column until it.column + it.columns }
        return if (place == null) row to column else place.row to place.column
    }

    /** The table or picture at [index] goes; the caret goes to the line before it (or after it). */
    private fun removeBlock(index: Int) {
        val box = boxOf(index)
        blocks.removeAt(index)
        countIn(box, -1)
        if (blocks.none { it.isText }) {
            blocks.add(index.coerceAtMost(blocks.size), Block.paragraph())
            countIn(box, 1)
        }
        tableCell = null
        cellIn = false
        val before = (index - 1 downTo 0).firstOrNull { blocks[it].isText }
        val after = (index until blocks.size).firstOrNull { blocks[it].isText }
        pendingFocus = when {
            before != null -> before to blocks[before].plainText.length
            after != null -> after to 0
            else -> null
        }
        focused = before ?: after ?: -1
    }

    // ---- saving ----

    /**
     * The blocks as the page keeps them: each tag written back into its line as the marker word,
     * and the empty lines left out ([savedPlaces]).
     */
    fun blocksForSave(): List<Block> {
        val places = savedPlaces()
        return blocks.filterIndexed { i, _ -> places[i] >= 0 }.map(::withTagWritten)
    }

    private fun withTagWritten(b: Block): Block {
        val tag = b.tag ?: return b
        val first = b.spans.firstOrNull() ?: Span("")
        return b.copy(spans = SpanEdit.normalize(listOf(first.copy(text = "#$tag ", link = null, image = null)) + b.spans), tag = null)
    }

    /** Reads page.justify's line (as "2:center, 5, s2=6/12/0") onto the blocks. */
    fun loadJustify(line: String) {
        for (entry in line.split(',').map { it.trim() }.filter { it.isNotEmpty() }) {
            if (entry.startsWith("s") && '=' in entry) {
                val i = entry.substring(1, entry.indexOf('=')).toIntOrNull() ?: continue
                blocks.getOrNull(i)?.let { blocks[i] = it.copy(spacing = entry.substringAfter('=')) }
            } else {
                val i = entry.substringBefore(':').trim().toIntOrNull() ?: continue
                val mark = if (':' in entry) entry.substringAfter(':').trim() else "medium"
                blocks.getOrNull(i)?.let { blocks[i] = it.copy(mark = mark) }
            }
        }
        lastJustify = justifyLine()
    }

    /** The page's table layout line (page.columns): each look goes onto its table's block. */
    fun loadColumns(line: String) {
        for ((i, look) in TableLook.parse(line)) {
            blocks.getOrNull(i)?.takeIf { it.kind == "table" }?.let { blocks[i] = it.copy(look = look) }
        }
        lastColumns = columnsLine()
    }

    /** The tables' looks as page.columns takes them, each by where its table is in what a save writes. */
    fun columnsLine(): String {
        val places = savedPlaces()
        return TableLook.write(
            blocks.withIndex().mapNotNull { (i, b) -> b.look?.takeIf { b.kind == "table" && !it.bare && places[i] >= 0 }?.let { places[i] to it } }.toMap(),
        )
    }

    /** Cell Color: the caret's cell given [shade] (one of the nine named colours), or none. */
    fun setCellShade(shade: String?) {
        val (index, row, column) = tableCell ?: return
        val table = blocks.getOrNull(index)?.takeIf { it.kind == "table" } ?: return
        val look = (table.look ?: TableLook()).withShade(listOf(row to column), shade)
        if (look == table.look || (look.bare && table.look == null)) return
        remember(group = false)
        blocks[index] = table.copy(look = look)
        changed()
    }

    /** Hide Border / Show Border on the caret's table. */
    fun setBordersHidden(hidden: Boolean) {
        val index = tableCell?.first ?: return
        val table = blocks.getOrNull(index)?.takeIf { it.kind == "table" } ?: return
        if ((table.look?.borderless ?: false) == hidden) return
        remember(group = false)
        blocks[index] = table.copy(look = (table.look ?: TableLook()).withBorders(hidden))
        changed()
    }

    /** The blocks' alignment and room, as page.justify takes it, numbered as a save writes the blocks. */
    fun justifyLine(): String {
        val places = savedPlaces()
        val out = mutableListOf<String>()
        blocks.forEachIndexed { i, b -> if (places[i] >= 0) b.mark?.let { out += if (it == "medium") "${places[i]}" else "${places[i]}:$it" } }
        blocks.forEachIndexed { i, b -> if (places[i] >= 0) b.spacing?.let { out += "s${places[i]}=$it" } }
        return out.joinToString(", ")
    }

    companion object {
        val ALIGNS = setOf("left", "center", "right")

        /** A span with no marks, link or picture. */
        private val BARE = Span("")

        private val DATE_LINE = Regex("""(Monday|Tuesday|Wednesday|Thursday|Friday|Saturday|Sunday), \d{1,2} \p{L}+ \d{4}, \d{1,2}:\d{2}""")

        /** The tags a line can carry, by marker word (to-do is a task item, not a tag). */
        val TAGS = listOf(
            "important" to "Important", "question" to "Question", "remember" to "Remember for later",
            "definition" to "Definition", "highlight" to "Highlight", "contact" to "Contact",
            "address" to "Address", "phone" to "Phone number", "website" to "Web site to visit",
            "idea" to "Idea", "critical" to "Critical",
        )
        private val TAG_IDS = TAGS.map { it.first }.toSet()

        /** The text a span list shows, for tests and previews. */
        fun text(spans: List<Span>) = spans.joinToString("") { it.text }

        /** The words a block shows (its tag is drawn as a symbol, not as the marker). */
        fun visible(b: Block) = if (b.isText) text(b.spans) else b.text

        /** Takes a tag's marker word off the start of a line and keeps it as the block's tag. */
        fun withTagTakenOut(b: Block): Block {
            if (!b.isText) return b
            val words = text(b.spans)
            if (!words.startsWith("#")) return b
            val word = words.drop(1).takeWhile { it.isLetterOrDigit() }
            val id = word.lowercase()
            if (id !in TAG_IDS) return b
            val next = words.getOrNull(1 + word.length)
            val cut = when {
                next == ' ' -> 2 + word.length
                next == null -> 1 + word.length
                else -> return b
            }
            return b.copy(spans = SpanEdit.splitAt(b.spans, cut).second, tag = id)
        }
    }
}
