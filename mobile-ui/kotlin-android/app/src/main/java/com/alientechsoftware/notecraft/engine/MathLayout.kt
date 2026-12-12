package com.alientechsoftware.notecraft.engine

import org.json.JSONArray
import org.json.JSONObject

/**
 * A formula laid out by the engine (the bridge's `math_layout`): its size in pixels, and what
 * to draw, each shape placed from the formula's top left corner. A glyph is a character of a
 * KaTeX face (`Main-Regular`, `Size3-Regular`...), its origin on the baseline.
 */
data class MathLayout(val width: Float, val ascent: Float, val descent: Float, val shapes: List<MathShape>) {
    val height get() = ascent + descent

    companion object {
        /** The engine's answer read back; null when there is nothing to draw. */
        fun parse(json: String?): MathLayout? = runCatching {
            val o = JSONObject(json ?: return null)
            val list = o.optJSONArray("shapes") ?: JSONArray()
            val shapes = (0 until list.length()).mapNotNull { i -> list.optJSONObject(i)?.let(MathShape::parse) }
            MathLayout(o.optDouble("width").toFloat(), o.optDouble("ascent").toFloat(), o.optDouble("descent").toFloat(), shapes)
                .takeIf { it.width > 0f && it.height > 0f && it.shapes.isNotEmpty() }
        }.getOrNull()
    }
}

/** One thing a formula draws. [colour] is `#rrggbbaa`, or null for the page's text colour. */
sealed class MathShape {
    abstract val colour: String?

    data class Glyph(val x: Float, val y: Float, val face: String, val ch: String, val size: Float, override val colour: String?) : MathShape()
    data class Text(val x: Float, val y: Float, val text: String, val size: Float, val italic: Boolean, override val colour: String?) : MathShape()
    data class Line(val x1: Float, val y1: Float, val x2: Float, val y2: Float, val width: Float, val dashed: Boolean, override val colour: String?) : MathShape()
    data class Box(val x: Float, val y: Float, val width: Float, val height: Float, override val colour: String?) : MathShape()

    /** A path from ([x], [y]): steps like `["M", x, y]`, `["L", x, y]`, `["Q", ...]`, `["C", ...]`, `["Z"]`. */
    data class Outline(val x: Float, val y: Float, val fill: Boolean, val width: Float, val steps: List<List<Any>>, override val colour: String?) : MathShape()

    companion object {
        private fun JSONObject.f(key: String) = optDouble(key, 0.0).toFloat()
        private fun JSONObject.colour() = if (isNull("color")) null else optString("color").takeIf { it.startsWith("#") }

        fun parse(o: JSONObject): MathShape? = when (o.optString("t")) {
            "glyph" -> Glyph(o.f("x"), o.f("y"), o.optString("face"), o.optString("ch"), o.f("size"), o.colour()).takeIf { it.ch.isNotEmpty() }
            "text" -> Text(o.f("x"), o.f("y"), o.optString("text"), o.f("size"), o.optBoolean("italic"), o.colour())
            "line" -> Line(o.f("x1"), o.f("y1"), o.f("x2"), o.f("y2"), o.f("w"), o.optBoolean("dashed"), o.colour())
            "rect" -> Box(o.f("x"), o.f("y"), o.f("w"), o.f("h"), o.colour())
            "path" -> {
                val cmds = o.optJSONArray("cmds") ?: JSONArray()
                val steps = (0 until cmds.length()).mapNotNull { i ->
                    val c = cmds.optJSONArray(i) ?: return@mapNotNull null
                    listOf<Any>(c.optString(0)) + (1 until c.length()).map { c.optDouble(it, 0.0).toFloat() }
                }
                Outline(o.f("x"), o.f("y"), o.optBoolean("fill"), o.f("w"), steps, o.colour())
            }
            else -> null
        }
    }
}
