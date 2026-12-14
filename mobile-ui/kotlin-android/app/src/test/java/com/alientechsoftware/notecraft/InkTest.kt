package com.alientechsoftware.notecraft

import com.alientechsoftware.notecraft.engine.InkPage
import com.alientechsoftware.notecraft.engine.InkStroke
import com.alientechsoftware.notecraft.ui.InkLayer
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
    fun theEraserFindsTheInkAsPaintedNotOnlyItsReadings() {
        // Two readings far apart and the ribbon painted between them, 8 points wide.
        val wide = InkStroke("pen", "#202020", 8f, 1f, floatArrayOf(0f, 0f, 1f, 100f, 0f, 1f), floatArrayOf(0f, -4f, 100f, -4f, 100f, 4f, 0f, 4f))
        assertTrue("inside the outline, far from either reading", wide.touches(50f, 0f, 0f))
        assertTrue("within reach of its edge", wide.touches(50f, 7f, 4f))
        assertFalse(wide.touches(50f, 20f, 4f))
    }

    @Test
    fun theEraserTakesWhatItPassesOverBetweenReadings() {
        // A short upright stroke at x 50; the eraser goes from x 0 to x 100 in one move.
        val upright = InkStroke("pen", "#202020", 2f, 1f, floatArrayOf(50f, 0f, 1f, 50f, 10f, 1f), FloatArray(0))
        assertFalse(upright.touches(0f, 5f, 4f))
        assertFalse(upright.touches(100f, 5f, 4f))
        assertTrue(upright.touches(0f, 5f, 100f, 5f, 4f))
        assertFalse(upright.touches(0f, 30f, 100f, 30f, 4f))
        val layer = InkLayer(InkPage(null, true, listOf(upright)), editable = true)
        assertTrue(layer.eraseAlong(0f, 5f, 100f, 5f, 4f))
        assertTrue(layer.strokes.isEmpty())
    }

    @Test
    fun aRubIsOneStepAndKeepsAStrokeFinishedDuringIt() {
        val low = line.copy(colour = "#000000", dabs = floatArrayOf(10f, 60f, 1f, 70f, 60f, 1f))
        val layer = InkLayer(InkPage(null, true, listOf(line, low)), editable = true)
        layer.startRub()
        assertFalse(layer.eraseAt(500f, 500f, 4f))
        assertFalse("a rub that takes nothing is no step", layer.canUndo())
        // The pen's last stroke is finished (and added) as the rub begins.
        val late = line.copy(colour = "#00ff00", dabs = floatArrayOf(10f, 200f, 1f, 70f, 200f, 1f))
        layer.add(late)
        assertTrue(layer.eraseAt(40f, 20f, 4f))
        assertTrue(layer.eraseAt(40f, 60f, 4f))
        layer.endRub()
        assertEquals(listOf(late), layer.strokes.toList())
        layer.undo()
        assertEquals("one undo brings back the whole rub and keeps the late stroke", listOf(line, low, late), layer.strokes.toList())
        layer.undo()
        assertEquals(listOf(line, low), layer.strokes.toList())
    }

    @Test
    fun theDesktopsStrokeSettingsGoBackAsTheyCame() {
        val json = """{"text": null, "complete": true, "strokes": [
            {"tool": "brush-pen", "colour": "#202020", "width": 6, "gain": 1, "dabs": [1, 2, 1, 3, 4, 1], "brush_trim": [1.5, 2.25], "group": 7},
            {"tool": "fountain-pen", "colour": "#202020", "width": 4, "gain": 1, "dabs": [1, 2, 1], "fountain_flipped": true}]}"""
        val strokes = InkPage.parse(json).strokes
        assertEquals(7L, strokes[0].group)
        assertTrue(strokes[1].fountainFlipped)
        val sent = JSONArray(InkStroke.listToJson(strokes.map { it.movedBy(1f, 1f) }))
        assertEquals(2.25, sent.getJSONObject(0).getJSONArray("brush_trim").getDouble(1), 0.0)
        assertEquals(7L, sent.getJSONObject(0).getLong("group"))
        assertTrue(sent.getJSONObject(1).getBoolean("fountain_flipped"))
        assertEquals(strokes, InkPage.parse("""{"strokes": ${InkStroke.listToJson(strokes)}}""").strokes)
        val plain = JSONArray(InkStroke.listToJson(listOf(line))).getJSONObject(0)
        assertFalse("a plain stroke says nothing of them", plain.has("group") || plain.has("brush_trim") || plain.has("fountain_flipped"))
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
