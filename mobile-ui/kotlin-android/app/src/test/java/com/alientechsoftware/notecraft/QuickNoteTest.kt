package com.alientechsoftware.notecraft

import com.alientechsoftware.notecraft.engine.Block
import com.alientechsoftware.notecraft.engine.PageDoc
import com.alientechsoftware.notecraft.ui.PageEditor
import com.alientechsoftware.notecraft.ui.QuickNote
import com.alientechsoftware.notecraft.ui.isWellFormedShortcutToken
import com.alientechsoftware.notecraft.ui.newShortcutToken
import com.alientechsoftware.notecraft.ui.quickNoteFor
import com.alientechsoftware.notecraft.ui.tokenMatches
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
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
    fun onlyTheInstallsOwnTokenIsAccepted() {
        val token = "Ab3-_" + "x".repeat(38)
        assertTrue(tokenMatches(token, token))
        // What another app can send: nothing, a guess, or the token nearly right.
        assertFalse(tokenMatches(token, null))
        assertFalse(tokenMatches(token, ""))
        assertFalse(tokenMatches(token, "Zy9-_" + "q".repeat(38)))
        assertFalse(tokenMatches(token, token.dropLast(1)))
        assertFalse(tokenMatches(token, token + "a"))
        assertFalse(tokenMatches(token, " " + token))
        assertFalse(tokenMatches(token, "ab3-_" + "x".repeat(38)))
        // And nothing is accepted when no well-formed token is kept.
        assertFalse(tokenMatches(null, token))
        assertFalse(tokenMatches("", ""))
        assertFalse(tokenMatches("short", "short"))
    }

    @Test
    fun aMintedTokenIsLongUrlSafeAndNotRepeated() {
        val token = newShortcutToken()
        assertEquals(43, token.length)
        assertTrue(isWellFormedShortcutToken(token))
        assertTrue(token.all { it.isLetterOrDigit() || it == '-' || it == '_' })
        assertNotEquals(token, newShortcutToken())
        assertFalse(isWellFormedShortcutToken(null))
        assertFalse(isWellFormedShortcutToken(token.dropLast(1)))
        assertFalse(isWellFormedShortcutToken(token.dropLast(1) + "+"))
        assertFalse(isWellFormedShortcutToken(token.dropLast(1) + "="))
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
        assertEquals("the date stays as it was", date, ed.blocks[0])
    }
}
