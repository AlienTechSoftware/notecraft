package com.alientechsoftware.notecraft

import com.alientechsoftware.notecraft.engine.Block
import com.alientechsoftware.notecraft.engine.PageDoc
import com.alientechsoftware.notecraft.engine.Span
import com.alientechsoftware.notecraft.ui.PageEditor
import com.alientechsoftware.notecraft.ui.droppedPictureExtension
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PicturesTest {
    private fun editor(vararg blocks: Block) = PageEditor(
        PageDoc(
            path = "page", format = "cmgfm", title = "T", hasTitle = true, readOnly = false, editable = true, dir = null, body = "",
            blocks = blocks.toList(), boxes = null, boxesInText = false,
        ),
    )

    private val before = Block("paragraph", spans = listOf(Span("Before")))
    private val picture = Block("image", src = "assets/cat.png", alt = "A cat")
    private val after = Block("paragraph", spans = listOf(Span("After")))

    @Test
    fun deleteTakesThePictureAwayAndUndoBringsItBack() {
        val ed = editor(before, picture, after)
        ed.pictureBar = PageEditor.PictureBar(1, androidx.compose.ui.geometry.Rect.Zero)
        ed.deletePicture(1)
        assertEquals(listOf("Before", "After"), ed.blocks.map { it.plainText })
        assertNull("the bar goes with it", ed.pictureBar)
        ed.undo()
        assertEquals("assets/cat.png", ed.blocks[1].src)
    }

    /** Pictures dragged in together from another app go after the caret's line, in their order. */
    @Test
    fun picturesDroppedTogetherGoInAfterTheCaretInOrderAndOneUndoTakesThemOut() {
        val ed = editor(before, after)
        ed.focused = 0
        ed.insertImages(listOf("assets/one.png" to "one", "assets/two.png" to "two"))
        assertEquals(listOf("Before", "", "", "After"), ed.blocks.map { it.plainText })
        assertEquals(listOf("assets/one.png", "assets/two.png"), ed.blocks.subList(1, 3).map { it.src })
        assertEquals("the caret goes on the line after the last one", 3 to 0, ed.pendingFocus)
        ed.undo()
        assertEquals(listOf("Before", "After"), ed.blocks.map { it.plainText })
    }

    @Test
    fun onlyPicturesThePageCanShowAreTakenFromADrop() {
        assertEquals("png", droppedPictureExtension("image/png", emptyList()))
        assertEquals("svg", droppedPictureExtension("image/svg+xml", emptyList()))
        // A source that names no type for the item: the drag's own description says.
        assertEquals("jpeg", droppedPictureExtension(null, listOf("image/jpeg")))
        assertNull(droppedPictureExtension(null, listOf("text/plain")))
        // The item's own type wins over the description.
        assertNull(droppedPictureExtension("application/pdf", listOf("image/png")))
        // A picture the page cannot show is not taken.
        assertNull(droppedPictureExtension("image/heic", emptyList()))
    }

    @Test
    fun aPageLeftWithoutLinesGetsAnEmptyOne() {
        val ed = editor(picture)
        ed.deletePicture(0)
        assertEquals(1, ed.blocks.size)
        assertEquals("paragraph", ed.blocks[0].kind)
    }

    @Test
    fun deleteOnALineDoesNothing() {
        val ed = editor(before, picture)
        ed.deletePicture(0)
        assertEquals(2, ed.blocks.size)
        assertEquals(false, ed.canUndo())
    }

    @Test
    fun altTextAndATurnedFileEachKeepTheRest() {
        val ed = editor(before, picture, after)
        ed.setPicture(1, alt = "A cat asleep")
        assertEquals("A cat asleep", ed.blocks[1].alt)
        assertEquals("assets/cat.png", ed.blocks[1].src)
        ed.setPicture(1, src = "assets/cat-2.png")
        assertEquals("assets/cat-2.png", ed.blocks[1].src)
        assertEquals("A cat asleep", ed.blocks[1].alt)
        ed.undo()
        assertEquals("assets/cat.png", ed.blocks[1].src)
    }

    @Test
    fun aResizedPictureKeepsItsWidthAndUndoGivesBackItsOwnSize() {
        val ed = editor(before, picture, after)
        ed.setPictureWidth(1, 180.0)
        assertEquals(180.0, ed.blocks[1].width!!, 0.0)
        assertEquals("assets/cat.png", ed.blocks[1].src)
        ed.undo()
        assertNull(ed.blocks[1].width)
    }
}
