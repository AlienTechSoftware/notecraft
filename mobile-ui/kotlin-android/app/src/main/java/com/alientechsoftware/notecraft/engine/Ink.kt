package com.alientechsoftware.notecraft.engine

import org.json.JSONArray
import org.json.JSONObject

/**
 * One stroke of a page's ink, as the bridge hands it over (`mobile-ui/kotlin-android/bridge/src/ink.rs`): the
 * pen's readings, x, y and pressure in turn, in page points, and the outline to paint.
 */
data class InkStroke(
    val tool: String,
    val colour: String,
    val width: Float,
    val gain: Float,
    val dabs: FloatArray,
    val outline: FloatArray,
) {
    val highlighter get() = tool == "highlighter"

    /** Whether the stroke passes within [radius] of ([x], [y]), for the stroke eraser. */
    fun touches(x: Float, y: Float, radius: Float): Boolean {
        val reach = radius + width / 2f
        var i = 0
        while (i + 1 < dabs.size) {
            val dx = dabs[i] - x
            val dy = dabs[i + 1] - y
            if (dx * dx + dy * dy <= reach * reach) return true
            i += 3
        }
        return false
    }

    /** The same stroke [dx], [dy] points over (its readings in threes, its outline in twos). */
    fun movedBy(dx: Float, dy: Float): InkStroke = copy(
        dabs = FloatArray(dabs.size) { i -> dabs[i] + when (i % 3) { 0 -> dx; 1 -> dy; else -> 0f } },
        outline = FloatArray(outline.size) { i -> outline[i] + if (i % 2 == 0) dx else dy },
    )

    /** Whether most of the stroke (three readings in five) lies inside [loop], points as x, y pairs. */
    fun within(loop: FloatArray): Boolean {
        val readings = dabs.size / 3
        if (readings == 0 || loop.size < 6) return false
        var inside = 0
        for (r in 0 until readings) if (insideLoop(loop, dabs[r * 3], dabs[r * 3 + 1])) inside++
        return inside * 5 >= readings * 3
    }

    fun toJson(): JSONObject = JSONObject().apply {
        put("tool", tool); put("colour", colour); put("width", width.toDouble()); put("gain", gain.toDouble())
        put("dabs", JSONArray().apply { dabs.forEach { put(it.toDouble()) } })
    }

    override fun equals(other: Any?) = other is InkStroke && tool == other.tool && colour == other.colour &&
        width == other.width && gain == other.gain && dabs.contentEquals(other.dabs)

    override fun hashCode() = (tool.hashCode() * 31 + colour.hashCode()) * 31 + dabs.contentHashCode()

    companion object {
        private fun floats(a: JSONArray?): FloatArray = if (a == null) FloatArray(0) else FloatArray(a.length()) { a.optDouble(it, 0.0).toFloat() }

        fun parse(o: JSONObject): InkStroke = InkStroke(
            tool = o.optString("tool", "pen"),
            colour = o.optString("colour", "#202020"),
            width = o.optDouble("width", 3.0).toFloat(),
            gain = o.optDouble("gain", 1.0).toFloat(),
            dabs = floats(o.optJSONArray("dabs")),
            outline = floats(o.optJSONArray("outline")),
        )

        fun listToJson(strokes: List<InkStroke>): String = JSONArray().apply { strokes.forEach { put(it.toJson()) } }.toString()
    }
}

/** A page's ink as opened: the file's text (for the save's check), whether all of it could be read, and the strokes. */
data class InkPage(val text: String?, val complete: Boolean, val strokes: List<InkStroke>) {
    companion object {
        fun parse(json: String): InkPage {
            val o = runCatching { JSONObject(json) }.getOrNull() ?: return InkPage(null, false, emptyList())
            val list = o.optJSONArray("strokes")
            val strokes = (0 until (list?.length() ?: 0)).mapNotNull { i -> list?.optJSONObject(i)?.let(InkStroke::parse) }
            return InkPage(if (o.isNull("text")) null else o.optString("text"), o.optBoolean("complete", false), strokes)
        }
    }
}

/** Whether ([x], [y]) is inside the closed loop of x, y pairs (crossings of a ray to the right). */
fun insideLoop(loop: FloatArray, x: Float, y: Float): Boolean {
    var inside = false
    val n = loop.size / 2
    var j = n - 1
    for (i in 0 until n) {
        val xi = loop[i * 2]
        val yi = loop[i * 2 + 1]
        val xj = loop[j * 2]
        val yj = loop[j * 2 + 1]
        if ((yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi) inside = !inside
        j = i
    }
    return inside
}

/** A pen on the DRAW tab: what kind it is, its colour and its width at full pressure, in points. */
data class Nib(val tool: String, val colour: String, val width: Float, val label: String) {
    val isHighlighter get() = tool == "highlighter"

    /** The same kind of pen in another colour or width, named for its colour. */
    fun with(colour: String = this.colour, width: Float = this.width) = copy(colour = colour, width = width, label = InkPalette.label(tool, colour))

    fun toJson(): JSONObject = JSONObject().put("tool", tool).put("colour", colour).put("width", width.toDouble())

    companion object {
        /** A kept pen, or null when it isn't one (a pen's kind, a #rrggbb colour, a width in range). */
        fun parse(o: JSONObject?): Nib? {
            o ?: return null
            val tool = o.optString("tool").takeIf { it == "pen" || it == "highlighter" } ?: return null
            val colour = o.optString("colour").takeIf { Regex("#[0-9a-fA-F]{6}").matches(it) } ?: return null
            val widths = InkPalette.widths(tool)
            val width = o.optDouble("width", Double.NaN).toFloat().takeIf { it.isFinite() && it in widths.first()..widths.last() } ?: return null
            return Nib(tool, colour.lowercase(), width, InkPalette.label(tool, colour))
        }
    }
}

/**
 * The colours and widths a pen or highlighter can take, as many as phone note apps offer: 16 pen
 * colours, 15 highlighter colours, 9 widths each (pens 0.25 to 5 mm, highlighters 1.5 to 10 mm).
 * The colour values are our own.
 */
object InkPalette {
    val PEN_COLOURS = listOf(
        "Yellow" to "#f2c200", "Orange" to "#ee7d1c", "Pink" to "#e4559a", "Red" to "#d02121",
        "Indigo" to "#3d3db8", "Purple" to "#7a2fbf", "Plum" to "#8b3c6c", "Dark blue" to "#1a2e78",
        "Sky blue" to "#2f8fe0", "Light blue" to "#7cc4f2", "Green" to "#167f3d", "Light green" to "#6cbf4a",
        "Black" to "#202020", "Dark grey" to "#4a4a4a", "Grey" to "#8c8c8c", "Off-white" to "#f1f1ec",
    )
    val HIGHLIGHTER_COLOURS = listOf(
        "Yellow" to "#ffdd33", "Lime" to "#c8f03c", "Aqua" to "#4fe3e3", "Pink" to "#ff8ad0", "Orange" to "#ffb347",
        "Light green" to "#6fe39a", "Pale blue" to "#9cc9ff", "Rose" to "#f4a7b9", "Crimson" to "#e0475b",
        "Green" to "#3fbf5f", "Blue" to "#4c8df0", "Lavender" to "#c3a6f2", "Red" to "#ff5a4f",
        "Light grey" to "#d0d0d0", "Grey" to "#a0a0a0",
    )

    /** Pen widths in points, thinnest first (about 0.25 mm to 5 mm). */
    val PEN_WIDTHS = listOf(0.7f, 1f, 1.5f, 2f, 3f, 4.5f, 6.5f, 9.5f, 14f)

    /** Highlighter widths in points (about 1.5 mm to 10 mm). */
    val HIGHLIGHTER_WIDTHS = listOf(4.5f, 6f, 8f, 10f, 14f, 17f, 20f, 24f, 28f)

    fun colours(tool: String) = if (tool == "highlighter") HIGHLIGHTER_COLOURS else PEN_COLOURS

    fun widths(tool: String) = if (tool == "highlighter") HIGHLIGHTER_WIDTHS else PEN_WIDTHS

    /** "Red pen", "Yellow highlighter"; a colour off the palette is just "Pen". */
    fun label(tool: String, colour: String): String {
        val kind = if (tool == "highlighter") "highlighter" else "pen"
        val name = colours(tool).firstOrNull { it.second.equals(colour, ignoreCase = true) }?.first
        return if (name == null) kind.replaceFirstChar { it.uppercase() } else "$name $kind"
    }
}
