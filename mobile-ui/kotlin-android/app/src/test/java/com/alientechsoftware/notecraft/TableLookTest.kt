package com.alientechsoftware.notecraft

import com.alientechsoftware.notecraft.engine.Block
import com.alientechsoftware.notecraft.engine.CellLook
import com.alientechsoftware.notecraft.engine.CellSpan
import com.alientechsoftware.notecraft.engine.PageDoc
import com.alientechsoftware.notecraft.engine.Span
import com.alientechsoftware.notecraft.engine.TableLook
import com.alientechsoftware.notecraft.ui.PageEditor
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TableLookTest {
    @Test
    fun theDesktopsLineIsReadAndWrittenTheSame() {
        val line = "1:100,100!; 1@0.0=c~yellow,1.1=~blue; 1+1.0=1x2; 6:120,200"
        val looks = TableLook.parse(line)
        assertEquals(listOf(100f, 100f), looks[1]?.widths)
        assertTrue(looks[1]!!.borderless)
        assertEquals(CellLook('c', "yellow"), looks[1]?.cell(0, 0))
        assertEquals(CellLook(null, "blue"), looks[1]?.cell(1, 1))
        assertEquals(listOf(CellSpan(1, 0, 1, 2)), looks[1]?.spans)
        assertEquals(line, TableLook.write(looks))
        assertEquals("3:!", TableLook.write(TableLook.parse("3:!")))
    }

    @Test
    fun whatDoesntReadIsLeftOut() {
        assertEquals("", TableLook.write(TableLook.parse("x:1,2; 2@0.0=q; 3@0.0=~pink; 4+0.0=1x1; ;")))
        assertEquals("2:40,900", TableLook.write(TableLook.parse("2:5,5000")))
    }

    @Test
    fun aTablesFirstPartOfEachKindIsTheOneKept() {
        // as the desktop reads it: cell looks and merges before the widths don't stand in for them
        val look = TableLook.parse("1@0.0=~red; 1+0.0=1x2; 1:80,120; 1:200!; 1@0.0=~blue; 1+0.0=2x1")[1]!!
        assertEquals(listOf(80f, 120f), look.widths)
        assertEquals(false, look.borderless)
        assertEquals(CellLook(null, "red"), look.cell(0, 0))
        assertEquals(listOf(CellSpan(0, 0, 1, 2)), look.spans)
        assertEquals("a part that doesn't read doesn't count", listOf(90f), TableLook.parse("2:; 2:90")[2]?.widths)
    }

    @Test
    fun rowsAndColumnsCarryTheirLooks() {
        val look = TableLook.parse("0:100,150,200; 0@1.1=~red,2.2=r; 0+1.0=2x1")[0]!!
        val below = look.rowInserted(1)
        assertEquals(CellLook(null, "red"), below.cell(2, 1))
        assertEquals(CellSpan(2, 0, 2, 1), below.spans.single())
        val inside = look.rowInserted(2)
        assertEquals("a row put in inside a merged cell makes it longer", CellSpan(1, 0, 3, 1), inside.spans.single())
        val gone = look.rowRemoved(1)
        assertNull(gone.cell(1, 1))
        assertEquals(CellLook('r', null), gone.cell(1, 2))
        assertTrue("a merge left 1 by 1 is no merge", gone.spans.isEmpty())
        val wider = look.columnInserted(1, 90f)
        assertEquals(listOf(100f, 90f, 150f, 200f), wider.widths)
        assertEquals(CellLook(null, "red"), wider.cell(1, 2))
        val narrower = look.columnRemoved(0)
        assertEquals(listOf(150f, 200f), narrower.widths)
        assertEquals(CellLook(null, "red"), narrower.cell(1, 0))
    }

    private fun editor(vararg blocks: Block) = PageEditor(
        PageDoc(
            path = "page", format = "html", title = "T", hasTitle = true, readOnly = false, editable = true, dir = null, body = "",
            blocks = blocks.toList(), boxes = null, boxesInText = false,
        ),
    )

    private val table = Block("table", head = listOf(listOf(Span("A")), listOf(Span("B"))), rows = listOf(listOf(listOf(Span("1")), listOf(Span("2")))))

    @Test
    fun aTablesLookMovesWithItAndItsCellsTakeColours() {
        val ed = editor(Block.paragraph("Before"), table)
        ed.loadColumns("1:80,120; 1@1.0=~green")
        assertEquals("1:80,120; 1@1.0=~green", ed.lastColumns)
        // a line put in above the table: its look follows it to block 2
        ed.focused = 0
        ed.appendParagraph()
        ed.blocks.add(0, Block.paragraph("New"))
        assertEquals("2:80,120; 2@1.0=~green", ed.columnsLine())
        // Cell Color and Hide Border on the caret's cell
        ed.tableCell = Triple(2, 0, 1)
        ed.setCellShade("yellow")
        ed.setBordersHidden(true)
        assertEquals("2:80,120!; 2@0.1=~yellow,1.0=~green", ed.columnsLine())
        // a row put in above the caret's row moves the colours down
        ed.tableCommand("above")
        assertEquals("2:80,120!; 2@1.1=~yellow,2.0=~green", ed.columnsLine())
        ed.setCellShade(null)
        assertNull("the caret's cell has no colour now", ed.blocks[2].look?.cell(1, 1)?.shade)
        assertEquals("2:80,120!; 2@2.0=~green", ed.columnsLine())
        ed.undo()
        assertEquals("2:80,120!; 2@1.1=~yellow,2.0=~green", ed.columnsLine())
    }

    @Test
    fun homesCommandsWorkInACell() {
        val words = Block("table", head = listOf(listOf(Span("Day")), listOf(Span("Plan"))), rows = listOf(listOf(listOf(Span("Sat")), listOf(Span("Hike at nine")))))
        val ed = editor(Block.paragraph("Before"), words)
        // as the cell's field does when it takes the caret
        ed.focused = 1
        ed.tableCell = Triple(1, 1, 1)
        ed.cellIn = true
        // the caret in "Hike": Bold takes the word
        ed.cellSelection = androidx.compose.ui.text.TextRange(2)
        ed.toggleMark(com.alientechsoftware.notecraft.engine.SpanEdit.Mark.Bold)
        assertEquals(listOf(Span("Hike", bold = true), Span(" at nine")), cell(ed))
        assertTrue(ed.markActive(com.alientechsoftware.notecraft.engine.SpanEdit.Mark.Bold))
        // a selection takes a colour; the field shows what is under the caret
        ed.cellSelection = androidx.compose.ui.text.TextRange(5, 12)
        ed.setSpan { it.copy(colour = "#C00000") }
        assertEquals(listOf(Span("Hike", bold = true), Span(" "), Span("at nine", colour = "#C00000")), cell(ed))
        assertEquals("#C00000", ed.spanAtCaret()?.colour)
        // alignment goes to the table's look, as the desktop keeps it
        ed.setAlign("center")
        assertEquals("center", ed.alignOfFocused())
        assertEquals("1@1.1=c", ed.columnsLine())
        ed.setAlign("left")
        assertEquals("", ed.columnsLine())
        // with the caret after the words, Italic sets how the next letters are typed
        ed.cellSelection = androidx.compose.ui.text.TextRange(12)
        ed.toggleMark(com.alientechsoftware.notecraft.engine.SpanEdit.Mark.Italic)
        ed.editCell(1, 1, 1, "Hike at nine!")
        assertEquals(Span("!", italic = true, colour = "#C00000"), cell(ed).last())
        // and the line commands stay out of the table
        ed.toggleList(ordered = false, task = false)
        assertEquals("table", ed.blocks[1].kind)
        ed.undo()
        assertEquals(listOf(Span("Hike", bold = true), Span(" "), Span("at nine", colour = "#C00000")), cell(ed))
    }

    @Test
    fun mergedCellsAreDrawnOnceOverWhatTheyTakeIn() {
        // a 3 x 3 table: the heading's first two cells merged, and the last column's lower two
        val look = TableLook.parse("0+0.0=1x2,1.2=2x1")[0]!!
        assertEquals(
            listOf(CellSpan(0, 0, 1, 2), CellSpan(0, 2, 1, 1), CellSpan(1, 0, 1, 1), CellSpan(1, 1, 1, 1), CellSpan(1, 2, 2, 1), CellSpan(2, 0, 1, 1), CellSpan(2, 1, 1, 1)),
            look.places(3, 3),
        )
        // a merge past the edge is cut at it; one over another merge is left out
        val odd = TableLook(spans = listOf(CellSpan(1, 1, 5, 5), CellSpan(2, 2, 1, 1), CellSpan(0, 0, 2, 2), CellSpan(9, 9, 2, 2)))
        assertEquals(listOf(CellSpan(0, 0, 1, 1), CellSpan(0, 1, 1, 1), CellSpan(0, 2, 1, 1), CellSpan(1, 0, 1, 1), CellSpan(1, 1, 2, 2), CellSpan(2, 0, 1, 1)), odd.places(3, 3))
        assertEquals(9, TableLook().places(3, 3).size)
        assertTrue(TableLook().places(0, 3).isEmpty())
    }

    @Test
    fun findOnPageLooksInTablesButNotUnderAMerge() {
        val words = Block("table", head = listOf(listOf(Span("Day")), listOf(Span("Plan"))), rows = listOf(listOf(listOf(Span("Sat")), listOf(Span("Hike at nine")))))
        val ed = editor(Block.paragraph("Plan the hike"), words)
        ed.find = "hike"
        assertEquals(listOf(com.alientechsoftware.notecraft.ui.FindHit(0, 9..12), com.alientechsoftware.notecraft.ui.FindHit(1, 0..3, 1, 1)), ed.findHits())
        // the second row's cells merged: the one under the merge isn't shown, so isn't found
        ed.blocks[1] = words.copy(look = TableLook(spans = listOf(CellSpan(1, 0, 1, 2))))
        assertEquals(listOf(com.alientechsoftware.notecraft.ui.FindHit(0, 9..12)), ed.findHits())
    }

    private fun cell(ed: PageEditor) = com.alientechsoftware.notecraft.ui.TableEdit.cell(ed.blocks[1], 1, 1)!!
}
