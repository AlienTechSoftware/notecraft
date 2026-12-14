package com.alientechsoftware.notecraft

import com.alientechsoftware.notecraft.engine.Block
import com.alientechsoftware.notecraft.engine.CellSpan
import com.alientechsoftware.notecraft.engine.PageDoc
import com.alientechsoftware.notecraft.engine.Span
import com.alientechsoftware.notecraft.engine.TableLook
import com.alientechsoftware.notecraft.ui.PageEditor
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PageEditorTest {
    private fun editor(vararg blocks: Block, editable: Boolean = true) = PageEditor(
        PageDoc(
            path = "page", format = "html", title = "T", hasTitle = true, readOnly = !editable, editable = editable, dir = null, body = "",
            blocks = blocks.toList(), boxes = null, boxesInText = false,
        ),
    )

    @Test
    fun typingAfterUndoIsAStepOfItsOwn() {
        val ed = editor(Block.paragraph("one"))
        ed.split(0, 3)
        ed.editText(1, "x")
        ed.undo()
        assertTrue(ed.canRedo())
        // At once, as typing goes: still a new step, and Redo has nothing left to bring back.
        ed.editText(1, "y")
        assertFalse(ed.canRedo())
        ed.undo()
        assertEquals(listOf("one", ""), ed.blocks.map { it.plainText })
    }

    @Test
    fun aTaggedLineKeepsItsTagAsAListItem() {
        val ed = editor(Block.paragraph("Call back").copy(tag = "phone"))
        ed.focused = 0
        ed.toggleList(ordered = false, task = false)
        assertEquals("item", ed.blocks[0].kind)
        assertEquals("phone", ed.blocks[0].tag)
        ed.toggleList(ordered = false, task = false)
        assertEquals("paragraph", ed.blocks[0].kind)
        assertEquals("phone", ed.blocks[0].tag)
    }

    private fun table(rows: Int, columns: Int) =
        Block("table", head = List(columns) { listOf(Span("h$it")) }, rows = List(rows - 1) { r -> List(columns) { listOf(Span("$r.$it")) } })

    @Test
    fun afterADeleteTheCaretGoesToTheCellShownWhereItWas() {
        // Row 1's second and third cells are merged; the caret is in the last column.
        val ed = editor(Block.paragraph("Before"), table(2, 4).copy(look = TableLook(spans = listOf(CellSpan(1, 1, 1, 2)))))
        ed.tableCell = Triple(1, 1, 3)
        ed.tableCommand("deleteColumn")
        assertEquals("the merged cell's first, not the cell under it", Triple(1, 1, 1), ed.tableCell)
        // Rows 1 and 2 merged in the first column; the caret in the last row.
        val rows = editor(Block.paragraph("Before"), table(4, 2).copy(look = TableLook(spans = listOf(CellSpan(1, 0, 2, 1)))))
        rows.tableCell = Triple(1, 3, 0)
        rows.tableCommand("deleteRow")
        assertEquals(Triple(1, 1, 0), rows.tableCell)
    }

    @Test
    fun aToDoOnAPageThatCantBeEditedStaysAsItIs() {
        val ed = editor(Block("item", spans = listOf(Span("Milk")), task = false), editable = false)
        ed.toggleTask(0)
        assertEquals(false, ed.blocks[0].task)
        assertFalse(ed.canUndo())
    }
}
