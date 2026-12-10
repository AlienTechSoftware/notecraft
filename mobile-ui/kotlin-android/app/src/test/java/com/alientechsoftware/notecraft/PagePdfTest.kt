package com.alientechsoftware.notecraft

import com.alientechsoftware.notecraft.ui.PagePdf
import org.junit.Assert.assertEquals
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
    fun theFileIsNamedAfterThePage() {
        assertEquals("Weekend plan.pdf", PagePdf.fileName("Weekend plan"))
        assertEquals("a b c.pdf", PagePdf.fileName("a/b:c"))
        assertEquals("Untitled page.pdf", PagePdf.fileName("  ?*  "))
        assertEquals("Untitled page.pdf", PagePdf.fileName("..."))
        assertEquals(80 + 4, PagePdf.fileName("x".repeat(200)).length)
    }
}
