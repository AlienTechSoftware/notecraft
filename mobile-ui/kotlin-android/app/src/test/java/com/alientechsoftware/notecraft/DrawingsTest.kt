package com.alientechsoftware.notecraft

import com.alientechsoftware.notecraft.engine.Block
import com.alientechsoftware.notecraft.engine.PageBox
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test

class DrawingsTest {
    /** A drawing made on the desktop goes back to the bridge as it came, links and all. */
    @Test
    fun aDrawingIsHandedBackAsItCame() {
        val sent = JSONObject("""{"t":"drawing","alt":"A sketch","svg":"assets/s.svg","data":"assets/s.json","raw":"assets/s.isf","emoji":["*"]}""")
        val block = Block.parse(sent)
        assertEquals("drawing", block.kind)
        val back = block.toJson()
        for (key in listOf("t", "alt", "svg", "data", "raw")) assertEquals(key, sent.getString(key), back.getString(key))
        assertEquals("*", back.getJSONArray("emoji").getString(0))
    }

    /** A box's group from the desktop is kept, so a save on the phone doesn't break it up. */
    @Test
    fun aBoxKeepsItsGroup() {
        val box = PageBox.parse(JSONObject("""{"x":1,"y":2,"width":300,"blocks":2,"background":false,"group":7}"""))
        assertEquals(7L, box.group)
        assertEquals(7L, box.toJson().getLong("group"))
        assertEquals(0L, PageBox.parse(JSONObject("""{"blocks":1}""")).group)
    }

    /** A box's own paper, colour and least height from the desktop are kept through a save on the phone. */
    @Test
    fun aBoxKeepsItsBackground() {
        val box = PageBox.parse(JSONObject("""{"x":0,"y":0,"width":300,"blocks":2,"background":false,"group":0,"paper":"college","color":"teal","min_height":260}"""))
        assertEquals("college", box.paper)
        assertEquals("teal", box.color)
        assertEquals(260.0, box.minHeight!!, 0.0)
        val back = box.toJson()
        assertEquals("college", back.getString("paper"))
        assertEquals("teal", back.getString("color"))
        assertEquals(260.0, back.getDouble("min_height"), 0.0)
        val plain = PageBox.parse(JSONObject("""{"blocks":1,"paper":null}"""))
        assertEquals(null, plain.paper)
        assertEquals(false, plain.toJson().has("paper"))
    }
}
