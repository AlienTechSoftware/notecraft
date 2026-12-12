package com.alientechsoftware.notecraft

import androidx.compose.ui.geometry.Offset
import com.alientechsoftware.notecraft.engine.InkPage
import com.alientechsoftware.notecraft.engine.InkStroke
import com.alientechsoftware.notecraft.engine.insideLoop
import com.alientechsoftware.notecraft.ui.InkLayer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class LassoTest {
    /** A pen stroke along a line from (x, y), [n] readings 1 point apart. */
    private fun stroke(x: Float, y: Float, n: Int = 5) =
        InkStroke("pen", "#202020", 3f, 1f, FloatArray(n * 3) { i -> when (i % 3) { 0 -> x + i / 3; 1 -> y; else -> 1f } }, floatArrayOf(x, y - 1, x + n, y - 1, x + n, y + 1, x, y + 1))

    private val square = floatArrayOf(0f, 0f, 100f, 0f, 100f, 100f, 0f, 100f)

    @Test
    fun aPointIsInsideOrOutsideTheLoop() {
        assertTrue(insideLoop(square, 50f, 50f))
        assertFalse(insideLoop(square, 150f, 50f))
        assertFalse(insideLoop(square, 50f, -1f))
    }

    @Test
    fun theLassoChoosesWhatIsMostlyInsideIt() {
        val inside = stroke(10f, 10f)
        val outside = stroke(200f, 200f)
        val half = stroke(99f, 50f) // 99 inside, 100 on the edge, 101-103 out: under three of five
        val layer = InkLayer(InkPage(null, true, listOf(inside, outside, half)), editable = true)
        val ring = layer.startLoop()
        square.forEach { ring.add(it) }
        layer.endLoop()
        assertEquals(listOf(inside), layer.chosen)
    }

    @Test
    fun theChoiceMovesAndDeletesAsOneStepEach() {
        val a = stroke(10f, 10f)
        val b = stroke(300f, 300f)
        val layer = InkLayer(InkPage(null, true, listOf(a, b)), editable = true)
        layer.startLoop().apply { square.forEach { add(it) } }
        layer.endLoop()
        layer.dragBy(Offset(20f, 5f))
        layer.dropChosen()
        assertEquals(30f, layer.strokes[0].dabs[0], 0.001f)
        assertEquals(15f, layer.strokes[0].dabs[1], 0.001f)
        assertEquals("the outline moves too", 30f, layer.strokes[0].outline[0], 0.001f)
        assertEquals(b, layer.strokes[1])
        assertTrue(layer.deleteChosen())
        assertEquals(listOf(b), layer.strokes.toList())
        layer.undo()
        assertEquals(2, layer.strokes.size)
        layer.undo()
        assertEquals(a, layer.strokes[0])
    }
}
