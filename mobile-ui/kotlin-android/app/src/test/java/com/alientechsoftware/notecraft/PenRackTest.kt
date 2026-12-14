package com.alientechsoftware.notecraft

import com.alientechsoftware.notecraft.engine.InkPalette
import com.alientechsoftware.notecraft.ui.InkLayer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class PenRackTest {
    @Test
    fun theRangesAreTheOnesPhoneNoteAppsOffer() {
        assertEquals(16, InkPalette.PEN_COLOURS.size)
        assertEquals(15, InkPalette.HIGHLIGHTER_COLOURS.size)
        assertEquals(9, InkPalette.PEN_WIDTHS.size)
        assertEquals(9, InkPalette.HIGHLIGHTER_WIDTHS.size)
        assertTrue("widths go from thin to thick", InkPalette.PEN_WIDTHS.zipWithNext().all { (a, b) -> a < b })
        // 0.25 mm and 5 mm in points (2.835 a millimetre), roughly
        assertEquals(0.7f, InkPalette.PEN_WIDTHS.first(), 0.05f)
        assertEquals(14.2f, InkPalette.PEN_WIDTHS.last(), 0.3f)
    }

    @Test
    fun aPenTakesItsColoursName() {
        val red = InkLayer.FIRST_RACK[0].with(colour = "#d02121")
        assertEquals("Red pen", red.label)
        assertEquals("Lavender highlighter", InkLayer.FIRST_RACK[4].with(colour = "#c3a6f2").label)
        assertEquals("Pen", InkLayer.FIRST_RACK[0].with(colour = "#123456").label)
    }

    @Test
    fun theRackIsKeptAndABrokenOneFallsBackPenByPen() {
        val changed = InkLayer.FIRST_RACK.toMutableList()
        changed[1] = changed[1].with(colour = "#7a2fbf", width = 6.5f)
        assertEquals(changed, InkLayer.rackFrom(InkLayer.rackJson(changed)))
        assertEquals(InkLayer.FIRST_RACK, InkLayer.rackFrom(null))
        assertEquals(InkLayer.FIRST_RACK, InkLayer.rackFrom("nonsense"))
        // a highlighter where a pen belongs, a width out of range, a colour that isn't one
        val bad = """[{"tool":"highlighter","colour":"#ffdd33","width":14},{"tool":"pen","colour":"#d02121","width":99},{"tool":"pen","colour":"red","width":3}]"""
        assertEquals(InkLayer.FIRST_RACK, InkLayer.rackFrom(bad))
    }
}
