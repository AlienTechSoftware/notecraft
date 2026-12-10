package com.alientechsoftware.notecraft

import com.alientechsoftware.notecraft.engine.Block
import com.alientechsoftware.notecraft.engine.PageDoc
import com.alientechsoftware.notecraft.engine.Span
import com.alientechsoftware.notecraft.ui.PageEditor
import com.alientechsoftware.notecraft.ui.fullAddress
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class LinksTest {
    /** A page of one line: "Next: " then a link whose second word is bold, then ".". */
    private fun editor() = PageEditor(
        PageDoc(
            path = "page", format = "cmgfm", title = "T", hasTitle = true, readOnly = false, editable = true, dir = null, body = "",
            blocks = listOf(
                Block(
                    "paragraph",
                    spans = listOf(Span("Next: "), Span("Right ", link = "../rtl/"), Span("to left", bold = true, link = "../rtl/"), Span(".")),
                ),
            ),
            boxes = null, boxesInText = false,
        ),
    )

    @Test
    fun aLinkIsEveryNeighbouringSpanThatLeadsToTheSameAddress() {
        val run = editor().linkAt(0, 8)!!
        assertEquals(6, run.start)
        assertEquals(19, run.end)
        assertEquals("Right to left", run.text)
        assertEquals("../rtl/", run.address)
        assertNull("no link on plain words", editor().linkAt(0, 2))
        assertNull("no link on the full stop", editor().linkAt(0, 19))
    }

    @Test
    fun removeLinkKeepsTheWordsAndTheirLook() {
        val ed = editor()
        ed.removeLink(ed.linkAt(0, 8)!!)
        val spans = ed.blocks[0].spans
        assertEquals("Next: Right to left.", spans.joinToString("") { it.text })
        assertNull(spans.firstOrNull { it.link != null })
        assertEquals("to left", spans.single { it.bold }.text)
    }

    @Test
    fun pastingOverALinkLeavesPlainWords() {
        val ed = editor()
        val run = ed.linkAt(0, 8)!!
        ed.replaceRange(0, run.start, run.end, "home")
        assertEquals("Next: home.", ed.blocks[0].plainText)
        assertNull(ed.blocks[0].spans.firstOrNull { it.link != null })
        ed.replaceRange(0, 6, 10, "")
        assertEquals("Cut leaves the rest", "Next: .", ed.blocks[0].plainText)
    }

    @Test
    fun editLinkReplacesTheWordsAndTheAddress() {
        val ed = editor()
        val run = ed.linkAt(0, 8)!!
        ed.setLink(0, run.start, run.end, "Left to right", "../ltr/")
        assertEquals("Next: Left to right.", ed.blocks[0].plainText)
        assertEquals("../ltr/", ed.linkAt(0, 7)!!.address)
    }

    @Test
    fun aBareWebAddressGetsItsSchemeAndAPathStaysAsWritten() {
        assertEquals("https://example.com", fullAddress("example.com", ""))
        assertEquals("mailto:a@b.c", fullAddress(" mailto:a@b.c ", ""))
        assertEquals("../right-to-left/", fullAddress("../right-to-left/", ""))
        assertEquals("./assets/notes.txt", fullAddress("./assets/notes.txt", ""))
        assertEquals("an address left as it was", "assets/notes.txt", fullAddress("assets/notes.txt", "assets/notes.txt"))
        assertEquals("a path into a folder beside the page", "assets/notes.txt", fullAddress("assets/notes.txt", ""))
        assertEquals("https://example.com/notes", fullAddress("example.com/notes", ""))
        assertEquals("https://www.example.com", fullAddress("www.example.com", ""))
    }
}
