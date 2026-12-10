package com.alientechsoftware.notecraft

import com.alientechsoftware.notecraft.engine.MathLayout
import com.alientechsoftware.notecraft.engine.MathShape
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class MathLayoutTest {
    @Test
    fun theEnginesShapesAreReadBack() {
        val json = """{"width":40.5,"ascent":20,"descent":8,"shapes":[
            {"t":"glyph","x":2,"y":12,"face":"Math-Italic","ch":"a","size":18,"color":null},
            {"t":"line","x1":0,"y1":15,"x2":40,"y2":15,"w":0.8,"dashed":false,"color":"#ff0000ff"},
            {"t":"path","x":1,"y":2,"fill":true,"w":0,"cmds":[["M",0,0],["L",3,4],["Z"]],"color":null},
            {"t":"nonsense"}]}"""
        val layout = MathLayout.parse(json)!!
        assertEquals(28f, layout.height, 0.001f)
        assertEquals(3, layout.shapes.size)
        assertEquals(MathShape.Glyph(2f, 12f, "Math-Italic", "a", 18f, null), layout.shapes[0])
        assertEquals("#ff0000ff", layout.shapes[1].colour)
        assertEquals(listOf(listOf<Any>("M", 0f, 0f), listOf<Any>("L", 3f, 4f), listOf<Any>("Z")), (layout.shapes[2] as MathShape.Outline).steps)
    }

    @Test
    fun nothingToDrawIsNoLayout() {
        assertNull(MathLayout.parse(null))
        assertNull(MathLayout.parse("null"))
        assertNull(MathLayout.parse("""{"width":0,"ascent":0,"descent":0,"shapes":[]}"""))
    }
}
