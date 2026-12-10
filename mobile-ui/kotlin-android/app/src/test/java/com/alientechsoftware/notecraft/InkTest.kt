package com.alientechsoftware.notecraft

import com.alientechsoftware.notecraft.engine.InkPage
import com.alientechsoftware.notecraft.engine.InkStroke
import org.json.JSONArray
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class InkTest {
    private val line = InkStroke("pen", "#d02121", 3f, 1f, floatArrayOf(10f, 20f, 1f, 40f, 20f, 1f, 70f, 20f, 1f), FloatArray(0))

    @Test
    fun theEraserFindsAStrokeNearItsReadings() {
        assertTrue(line.touches(41f, 24f, 4f))
        assertFalse(line.touches(40f, 60f, 4f))
    }

    @Test
    fun aStrokeGoesToTheBridgeAndComesBackTheSame() {
        val json = InkStroke.listToJson(listOf(line))
        val page = InkPage.parse("""{"text": "<svg/>", "complete": true, "strokes": $json}""")
        assertEquals("<svg/>", page.text)
        assertTrue(page.complete)
        assertEquals(listOf(line), page.strokes)
        assertEquals(9, JSONArray(json).getJSONObject(0).getJSONArray("dabs").length())
    }

    @Test
    fun aPageWithNoInkOrJunkReadsAsEmpty() {
        val none = InkPage.parse("""{"text": null, "complete": true, "strokes": []}""")
        assertNull(none.text)
        assertTrue(none.strokes.isEmpty())
        val junk = InkPage.parse("not json")
        assertFalse("junk is never drawn over", junk.complete)
        assertTrue(junk.strokes.isEmpty())
    }
}
