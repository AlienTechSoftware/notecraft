package com.alientechsoftware.notecraft

import com.alientechsoftware.notecraft.engine.Block
import com.alientechsoftware.notecraft.engine.PageBox
import com.alientechsoftware.notecraft.engine.PageDoc
import com.alientechsoftware.notecraft.engine.Span
import com.alientechsoftware.notecraft.engine.SpanEdit
import com.alientechsoftware.notecraft.engine.TableLook
import com.alientechsoftware.notecraft.ui.PageEditor
import org.junit.Assert.assertEquals
import org.junit.Test

/** What a save writes: the blocks a page reads back, and the lines and boxes numbered by them. */
class SaveFormTest {
    private fun editor(blocks: List<Block>, boxes: List<PageBox>? = null) = PageEditor(
        PageDoc(
            path = "page", format = "html", title = "T", hasTitle = true, readOnly = false, editable = true, dir = null, body = "",
            blocks = blocks, boxes = boxes, boxesInText = boxes != null,
        ),
    )

    private val table = Block("table", head = listOf(listOf(Span("A"))), rows = listOf(listOf(listOf(Span("1")))))

    @Test
    fun emptyLinesAreSavedAndTheLooksAfterThemKeepTheirBlocks() {
        val ed = editor(listOf(Block.paragraph("One"), Block.paragraph(""), Block.paragraph("  \t"), Block.paragraph("Two"), Block("quote"), table))
        ed.blocks[3] = ed.blocks[3].copy(mark = "center")
        ed.blocks[5] = table.copy(look = TableLook(borderless = true))
        assertEquals(listOf("One", "", "  \t", "Two", "", ""), ed.blocksForSave().map { it.plainText })
        assertEquals("3:center", ed.justifyLine())
        assertEquals("5:!", ed.columnsLine())
    }

    @Test
    fun aLineWithOnlyAPictureOrATagIsSaved() {
        val picture = Block("paragraph", spans = listOf(Span("", image = "assets/a.png")))
        val tagged = Block.paragraph("").copy(tag = "important")
        val ed = editor(listOf(picture, tagged, Block.paragraph("End")))
        assertEquals(3, ed.blocksForSave().size)
    }

    @Test
    fun eachBoxKeepsItsBlocksThroughEnterAndUndo() {
        val ed = editor(
            listOf(Block.paragraph("first"), Block.paragraph("second"), Block.paragraph("other box")),
            listOf(PageBox(0.0, 0.0, 300.0, 2, false, group = 4), PageBox(0.0, 200.0, 300.0, 1, false)),
        )
        ed.focused = 0
        ed.split(0, 3)
        assertEquals(listOf(3, 1), ed.boxes()!!.map { it.blocks })
        ed.undo()
        assertEquals(listOf(2, 1), ed.boxes()!!.map { it.blocks })
        ed.redo()
        assertEquals(listOf(3, 1), ed.boxes()!!.map { it.blocks })
        assertEquals(4L, ed.boxes()!!.first().group)
        // an empty line is one of its box's blocks
        ed.blocks[1] = Block.paragraph("")
        assertEquals(listOf(3, 1), ed.boxes()!!.map { it.blocks })
    }

    @Test
    fun aBoxedPageWithNoTextCountsTheLineItIsGiven() {
        val picture = Block("image", src = "assets/scan.png")
        val ed = editor(listOf(picture), listOf(PageBox(0.0, 0.0, 300.0, 1, false)))
        assertEquals(2, ed.blocks.size)
        ed.blocks[1] = Block.paragraph("typed")
        assertEquals(listOf(2), ed.boxes()!!.map { it.blocks })
    }

    @Test
    fun undoTakesBackWordsNotTheInksName() {
        val ed = editor(listOf(Block.paragraph("Words")))
        ed.focused = 0
        ed.editText(0, "Words typed")
        ed.nameInk(true)
        ed.undo()
        assertEquals("Words", ed.blocks[0].plainText)
        assertEquals(1, ed.blocks.count { it.isInk })
        ed.redo()
        assertEquals(1, ed.blocks.count { it.isInk })
    }

    @Test
    fun aPictureWithNoAltTextStaysWhenItsLineIsEdited() {
        val line = listOf(Span("See "), Span("", image = "assets/x.png"), Span(" here"))
        val typed = SpanEdit.applyEdit(line, "See  here", "See  there")
        assertEquals("assets/x.png", typed.single { it.image != null }.image)
        assertEquals("See  there", typed.joinToString("") { it.text })
    }
}
