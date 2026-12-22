package com.alientechsoftware.notecraft

import com.alientechsoftware.notecraft.engine.Block
import com.alientechsoftware.notecraft.engine.Span
import com.alientechsoftware.notecraft.ui.remappedPath
import com.alientechsoftware.notecraft.ui.retitleFirstHeading
import com.alientechsoftware.notecraft.ui.sameButFirstHeading
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class RenameTest {
    @Test
    fun aRenamedFolderTakesWhatIsKeptUnderItWithIt() {
        val from = "/notebooks/work/section"
        val to = "/notebooks/work/plans"
        assertEquals(to, remappedPath(from, from, to))
        assertEquals("$to/page", remappedPath("$from/page", from, to))
        assertEquals("$to/page/subpage", remappedPath("$from/page/subpage", from, to))
        assertEquals("a trailing slash on the old folder still matches", "$to/page", remappedPath("$from/page", "$from/", to))
        assertEquals("a sibling named alike does not move", "/notebooks/work/section-2/page", remappedPath("/notebooks/work/section-2/page", from, to))
        assertEquals("elsewhere does not move", "/notebooks/home/page", remappedPath("/notebooks/home/page", from, to))
        assertEquals("no answer, no move", "$from/page", remappedPath("$from/page", from, ""))
    }

    @Test
    fun aRenameThatMovedOnlyTheHeadingIsTold() {
        val before = "<h1>Old</h1>\n<p>Words</p>\n"
        assertTrue(sameButFirstHeading("html", before, "<h1>New</h1>\n<p>Words</p>\n"))
        assertTrue(sameButFirstHeading("cmgfm", "# Old\n\nWords\n", "# New\n\nWords\n"))
        assertTrue("CRLF lines too", sameButFirstHeading("cmgfm", "# Old\r\n\r\nWords\r\n", "# New\r\n\r\nWords\r\n"))
    }

    @Test
    fun wordsChangedElsewhereAreSomeoneElsesChange() {
        assertFalse(sameButFirstHeading("html", "<h1>Old</h1>\n<p>Words</p>\n", "<h1>New</h1>\n<p>Other words</p>\n"))
        assertFalse(sameButFirstHeading("cmgfm", "# Old\n\nWords\n", "# New\n\nWords, and more\n"))
        assertFalse("only the first heading is the title's", sameButFirstHeading("cmgfm", "# A\n\n# Old\n", "# A\n\n# New\n"))
        assertFalse("no heading at all", sameButFirstHeading("html", "<p>Words</p>", "<p>More</p>"))
    }

    @Test
    fun theOpenPagesHeadingMovesOnlyWhenItStillSaysTheOldTitle() {
        val words = Block.paragraph("Words")
        val blocks = mutableListOf(Block("heading", spans = listOf(Span("Old ", bold = true)), level = 1), words)
        assertTrue(retitleFirstHeading(blocks, "Old", "New"))
        assertEquals("New", blocks[0].plainText)
        assertEquals("still a top heading", 1, blocks[0].level)
        assertEquals(words, blocks[1])

        val retyped = mutableListOf(Block("heading", spans = listOf(Span("Mine")), level = 1))
        assertFalse(retitleFirstHeading(retyped, "Old", "New"))
        assertEquals("Mine", retyped[0].plainText)

        val second = mutableListOf(Block("heading", spans = listOf(Span("Old")), level = 2))
        assertFalse("a lower heading isn't the title", retitleFirstHeading(second, "Old", "New"))
    }
}
