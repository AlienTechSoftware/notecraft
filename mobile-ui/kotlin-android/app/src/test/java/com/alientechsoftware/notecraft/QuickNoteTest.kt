package com.alientechsoftware.notecraft

import com.alientechsoftware.notecraft.engine.Block
import com.alientechsoftware.notecraft.engine.PageDoc
import com.alientechsoftware.notecraft.ui.PageEditor
import com.alientechsoftware.notecraft.ui.QuickNote
import com.alientechsoftware.notecraft.ui.quickNoteFor
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class QuickNoteTest {
    private fun editor(vararg blocks: Block) = PageEditor(
        PageDoc(
            path = "page", format = "html", title = "", hasTitle = false, readOnly = false, editable = true, dir = null, body = "",
            blocks = blocks.toList(), boxes = null, boxesInText = false,
        ),
    )

    private val date = Block.paragraph("Wednesday, 9 December 2026, 10:00")

    @Test
    fun eachShortcutsActionNamesItsKindAndNothingElseDoes() {
        for (kind in QuickNote.entries) {
            assertEquals(kind, quickNoteFor("com.alientechsoftware.notecraft.action.QUICK_${kind.name.uppercase()}"))
        }
        assertNull(quickNoteFor("android.intent.action.MAIN"))
        assertNull(quickNoteFor(null))
        assertEquals(listOf("Note", "List", "Photo", "Audio"), QuickNote.entries.map { it.label })
    }

    @Test
    fun aNewNoteStartsUnderTheDate() {
        val ed = editor(date, Block.paragraph())
        assertEquals(1, ed.startBody(task = false))
        assertEquals(1, ed.focused)
        assertEquals("paragraph", ed.blocks[1].kind)
    }

    @Test
    fun aListStartsWithAToDoAndAPageWithOnlyItsDateGetsALine() {
        val ed = editor(date)
        val line = ed.startBody(task = true)
        assertEquals(1, line)
        assertEquals(false, ed.blocks[1].task)
        assertEquals("the date stays as it was", "paragraph", ed.blocks[0].kind)
    }
}
