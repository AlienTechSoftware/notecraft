package com.alientechsoftware.notecraft

import com.alientechsoftware.notecraft.engine.Block
import com.alientechsoftware.notecraft.engine.PageBox
import com.alientechsoftware.notecraft.engine.PageDoc
import com.alientechsoftware.notecraft.engine.Span
import com.alientechsoftware.notecraft.ui.PageEditor
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class FilesTest {
    private fun editor(vararg blocks: Block, title: String = "") = PageEditor(
        PageDoc(
            path = "page", format = "cmgfm", title = title, hasTitle = title.isNotEmpty(), readOnly = false, editable = true, dir = null, body = "",
            blocks = blocks.toList(), boxes = null, boxesInText = false,
        ),
    )

    private val before = Block("paragraph", spans = listOf(Span("Before")))
    private val card = Block.fileCard("report.pdf", "assets/report.pdf")

    @Test
    fun aCardIsAFileAndNotALineOfWords() {
        val file = card.fileCard
        assertNotNull(file)
        assertEquals("assets/report.pdf", file!!.src)
        assertEquals("report.pdf", file.name)
        assertEquals("PDF", file.label)
        assertTrue(file.printable)
        assertFalse(card.isText)
        assertEquals("the words stay readable", " report.pdf", card.plainText)
    }

    @Test
    fun theDesktopsCardIsReadAsAFileButALinkedPictureIsNot() {
        // [![](assets/brief.docx.png) brief.docx](assets/brief.docx), as the desktop app writes it.
        val desktop = Block(
            "paragraph",
            spans = listOf(Span("", link = "assets/brief.docx", image = "assets/brief.docx.png"), Span(" brief.docx", link = "assets/brief.docx")),
        )
        assertEquals("brief.docx", desktop.fileCard?.name)
        assertEquals(false, desktop.fileCard?.printable)
        val linkedPicture = Block("paragraph", spans = listOf(Span("logo", link = "https://example.org", image = "assets/logo.png"), Span(" our site")))
        assertNull(linkedPicture.fileCard)
        assertTrue(linkedPicture.isText)
        val wordsAfter = Block("paragraph", spans = listOf(Span("", link = "assets/a.pdf", image = "assets/a.pdf.svg"), Span(" and more words")))
        assertNull("other words make it a line", wordsAfter.fileCard)
        // A small picture that links to its full size is a picture, not a file's card.
        val thumbnail = Block("paragraph", spans = listOf(Span("", link = "assets/beach.jpg", image = "assets/beach-small.jpg"), Span(" beach.jpg", link = "assets/beach.jpg")))
        assertNull(thumbnail.fileCard)
        assertTrue(thumbnail.isText)
    }

    @Test
    fun aPrintoutsTitleIsTakenBackWithItUnlessItWasChangedSince() {
        val ed = editor(before, card)
        ed.addPrintout(1, 1)
        assertEquals("report.pdf", ed.title)
        ed.undo()
        assertEquals("Undo takes the title back with the pages", "", ed.title)
        ed.redo()
        assertEquals("report.pdf", ed.title)
        ed.title = "My trip"
        ed.undo()
        assertEquals("a title typed since is kept", "My trip", ed.title)
        assertTrue(ed.printoutPages(1).isEmpty())
    }

    @Test
    fun removingAPrintoutTakesEachPictureFromItsOwnBox() {
        // The card and the first page in one box, the second page and a line in the next.
        val blocks = listOf(card, Block.printoutPage("assets/report.pdf", 1), Block.printoutPage("assets/report.pdf", 2), Block.paragraph("After"))
        val ed = PageEditor(
            PageDoc(
                path = "page", format = "cmgfm", title = "", hasTitle = false, readOnly = false, editable = true, dir = null, body = "",
                blocks = blocks, boxes = listOf(PageBox(0.0, 0.0, 300.0, 2, false), PageBox(0.0, 400.0, 300.0, 2, false)), boxesInText = true,
            ),
        )
        ed.removePrintout(0)
        assertEquals(listOf(1, 1), ed.boxes()?.map { it.blocks })
    }

    @Test
    fun insertFilePutsACardAndALineAfterItThatDoesNotJoinIt() {
        val ed = editor(before)
        ed.focused = 0
        val at = ed.insertFile("report.pdf", "assets/report.pdf")
        assertEquals(1, at)
        assertEquals("assets/report.pdf", ed.blocks[1].fileCard?.src)
        assertEquals("assets/report.pdf.svg", ed.blocks[1].spans[0].image)
        assertTrue(ed.blocks[2].isText)
        ed.joinBackward(2)
        assertEquals("Backspace on the line after doesn't pull it into the card", 3, ed.blocks.size)
    }

    @Test
    fun aPrintoutFollowsTheCardAndCanBeTakenAwayAgain() {
        val ed = editor(before, card)
        ed.addPrintout(1, 2)
        assertEquals(listOf("assets/report.pdf.printout-001.png", "assets/report.pdf.printout-002.png"), ed.blocks.drop(2).take(2).map { it.src })
        assertEquals("Printout page 2", ed.blocks[3].alt)
        assertEquals("assets/report.pdf", ed.blocks[2].printoutOf)
        assertTrue("a line to write on after the pages", ed.blocks[4].isText)
        assertEquals("an untitled page takes the file's name", "report.pdf", ed.title)
        assertEquals(2..3, ed.printoutPages(1))
        ed.addPrintout(1, 2)
        assertEquals("only one printout at a time", 5, ed.blocks.size)
        ed.removePrintout(1)
        assertTrue(ed.printoutPages(1).isEmpty())
        assertEquals("assets/report.pdf", ed.blocks[1].fileCard?.src)
        assertEquals("the title stays", "report.pdf", ed.title)
        ed.undo()
        assertEquals(2..3, ed.printoutPages(1))
    }

    @Test
    fun aTitledPageKeepsItsTitle() {
        val ed = editor(before, card, title = "Trip")
        ed.addPrintout(1, 1)
        assertEquals("Trip", ed.title)
    }

    @Test
    fun aCardCanBeDeletedAndGivenAltText() {
        val ed = editor(before, card, Block.paragraph("After"))
        ed.setFileAlt(1, "The report")
        assertEquals("The report", ed.blocks[1].fileCard?.alt)
        assertEquals("report.pdf", ed.blocks[1].fileCard?.name)
        ed.deletePicture(1)
        assertEquals(listOf("Before", "After"), ed.blocks.map { it.plainText })
        ed.undo()
        assertEquals("The report", ed.blocks[1].fileCard?.alt)
    }
}
