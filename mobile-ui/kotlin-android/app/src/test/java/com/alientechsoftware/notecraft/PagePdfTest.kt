package com.alientechsoftware.notecraft

import com.alientechsoftware.notecraft.ui.PagePdf
import java.io.File
import java.nio.file.Files
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PagePdfTest {
    @Test
    fun aShortPageIsOneSheet() {
        assertEquals(listOf(300f), PagePdf.sheetEnds(listOf(100f, 200f), total = 300f, height = 770f))
    }

    @Test
    fun aSheetEndsBetweenLinesNotThroughOne() {
        // Lines end every 30 points; a sheet holds 100: it ends at 90, then 180, ...
        val lines = (1..10).map { it * 30f }
        assertEquals(listOf(90f, 180f, 270f, 300f), PagePdf.sheetEnds(lines, total = 300f, height = 100f))
    }

    @Test
    fun withNowhereToBreakTheSheetIsCutAtItsEnd() {
        // One tall picture: no break inside it, so it is cut where the sheet ends.
        assertEquals(listOf(100f, 200f, 250f), PagePdf.sheetEnds(emptyList(), total = 250f, height = 100f))
        // A break too near the top would leave the sheet mostly empty: it is not taken.
        assertEquals(listOf(100f, 200f, 250f), PagePdf.sheetEnds(listOf(10f, 120f), total = 250f, height = 100f))
    }

    @Test
    fun anEmptyPageIsStillOneSheet() {
        assertEquals(listOf(0f), PagePdf.sheetEnds(emptyList(), total = 0f, height = 100f))
    }

    @Test
    fun aRunawayPageStopsAtTheMostSheets() {
        val ends = PagePdf.sheetEnds(emptyList(), total = 1_000_000f, height = 100f)
        assertEquals(PagePdf.MAX_SHEETS, ends.size)
        assertEquals(1_000_000f, ends.last())
    }

    @Test
    fun aPageNeedingMoreThanTheMostSheetsIsRefused() {
        assertFalse(PagePdf.fitsSheets(PagePdf.sheetEnds(emptyList(), total = 1_000_000f, height = 100f), 100f))
        assertTrue(PagePdf.fitsSheets(PagePdf.sheetEnds(listOf(90f, 180f), total = 300f, height = 100f), 100f))
        assertTrue(PagePdf.fitsSheets(PagePdf.sheetEnds(emptyList(), total = 100f * PagePdf.MAX_SHEETS, height = 100f), 100f))
    }

    @Test
    fun whatReachesPastTheWordsStaysOnTheSheet() {
        // Ordinary words: centred as before.
        assertEquals(1f to 98.5f, PagePdf.placement(360f, 360f))
        // A table running 200 past the words' edge: moved left until its right edge is on the sheet.
        val (fit, left) = PagePdf.placement(360f, 560f)
        assertEquals(1f, fit)
        assertTrue(left + 560f <= PagePdf.SHEET_WIDTH)
        // Wider than the sheet: drawn smaller, from the left edge.
        assertEquals(0f, PagePdf.placement(360f, 1190f).second)
        assertEquals(0.5f, PagePdf.placement(360f, 1190f).first, 0.0001f)
    }

    @Test
    fun aNewPdfLeavesThoseSentBeforeUnlessTheyAreADayOld() {
        val send = Files.createTempDirectory("send").toFile()
        try {
            val now = 10L * 24 * 60 * 60 * 1000
            val recent = File(send, "1").apply { mkdirs(); File(this, "a.pdf").writeText("pdf"); setLastModified(now - 60_000) }
            val old = File(send, "2").apply { mkdirs(); File(this, "b.pdf").writeText("pdf"); setLastModified(now - 2 * 24 * 60 * 60 * 1000) }
            PagePdf.clearStale(send, now)
            assertTrue(File(recent, "a.pdf").exists())
            assertFalse(old.exists())
        } finally {
            send.deleteRecursively()
        }
    }

    @Test
    fun theFileIsNamedAfterThePage() {
        assertEquals("Weekend plan.pdf", PagePdf.fileName("Weekend plan"))
        assertEquals("a b c.pdf", PagePdf.fileName("a/b:c"))
        assertEquals("Untitled page.pdf", PagePdf.fileName("  ?*  "))
        assertEquals("Untitled page.pdf", PagePdf.fileName("..."))
        assertEquals(80 + 4, PagePdf.fileName("x".repeat(200)).length)
    }
}
