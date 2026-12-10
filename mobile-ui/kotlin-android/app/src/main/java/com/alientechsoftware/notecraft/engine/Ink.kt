package com.alientechsoftware.notecraft.engine

import org.json.JSONArray
import org.json.JSONObject

/**
 * One stroke of a page's ink, as the bridge hands it over (`mobile-ui/kotlin-android/bridge/src/ink.rs`): the
 * pen's readings, x, y and pressure in turn, in page points, and the outline to paint. The
 * desktop's own settings ([fountainFlipped], [brushTrim]: none or two distances, [group]) are
 * kept as they came, so a save here gives them back.
 */
data class InkStroke(
    val tool: String,
    val colour: String,
    val width: Float,
    val gain: Float,
    val dabs: FloatArray,
    val outline: FloatArray,
    val fountainFlipped: Boolean = false,
    val brushTrim: FloatArray = FloatArray(0),
    val group: Long = 0,
) {
    val highlighter get() = tool == "highlighter"

    /** The box round the ink (its outline, or its readings and half its width): left, top, right, bottom. */
    private val box: FloatArray by lazy {
        val b = floatArrayOf(Float.MAX_VALUE, Float.MAX_VALUE, -Float.MAX_VALUE, -Float.MAX_VALUE)
        if (outline.size >= 6) {
            var i = 0
            while (i + 1 < outline.size) { grow(b, outline[i], outline[i + 1], 0f); i += 2 }
        } else {
            var i = 0
            while (i + 1 < dabs.size) { grow(b, dabs[i], dabs[i + 1], width / 2f); i += 3 }
        }
        b
    }

    /** Whether the stroke passes within [radius] of ([x], [y]), for the stroke eraser. */
    fun touches(x: Float, y: Float, radius: Float): Boolean = touches(x, y, x, y, radius)

    /**
     * Whether an eraser of [radius] moved from ([x0], [y0]) to ([x1], [y1]) touches the stroke.
     * As on the desktop it asks of the ink as painted, its outline: a point inside it, or within
     * [radius] of its edge. A stroke with no outline is its readings joined, as wide as the pen.
     */
    fun touches(x0: Float, y0: Float, x1: Float, y1: Float, radius: Float): Boolean {
        val b = box
        if (minOf(x0, x1) > b[2] + radius || maxOf(x0, x1) < b[0] - radius || minOf(y0, y1) > b[3] + radius || maxOf(y0, y1) < b[1] - radius) return false
        if (outline.size >= 6) {
            if (enclosedBy(outline, x0, y0) || enclosedBy(outline, x1, y1)) return true
            val n = outline.size / 2
            for (i in 0 until n) {
                val j = (i + 1) % n
                if (segmentGap(x0, y0, x1, y1, outline[i * 2], outline[i * 2 + 1], outline[j * 2], outline[j * 2 + 1]) <= radius) return true
            }
            return false
        }
        val reach = radius + width / 2f
        val readings = dabs.size / 3
        if (readings == 1) return segmentGap(x0, y0, x1, y1, dabs[0], dabs[1], dabs[0], dabs[1]) <= reach
        for (r in 0 until readings - 1) {
            if (segmentGap(x0, y0, x1, y1, dabs[r * 3], dabs[r * 3 + 1], dabs[r * 3 + 3], dabs[r * 3 + 4]) <= reach) return true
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
        if (fountainFlipped) put("fountain_flipped", true)
        if (brushTrim.size == 2 && brushTrim.any { it > 0f }) put("brush_trim", JSONArray().apply { brushTrim.forEach { put(it.toDouble()) } })
        if (group != 0L) put("group", group)
    }

    override fun equals(other: Any?) = other is InkStroke && tool == other.tool && colour == other.colour &&
        width == other.width && gain == other.gain && dabs.contentEquals(other.dabs) &&
        fountainFlipped == other.fountainFlipped && brushTrim.contentEquals(other.brushTrim) && group == other.group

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
            fountainFlipped = o.optBoolean("fountain_flipped", false),
            brushTrim = floats(o.optJSONArray("brush_trim")).takeIf { it.size == 2 } ?: FloatArray(0),
            group = o.optLong("group", 0),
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

private fun grow(b: FloatArray, x: Float, y: Float, by: Float) {
    b[0] = minOf(b[0], x - by); b[1] = minOf(b[1], y - by); b[2] = maxOf(b[2], x + by); b[3] = maxOf(b[3], y + by)
}

/** Whether ([x], [y]) is inside the outline of x, y pairs as it is filled (the nonzero winding rule, as SVG fills it). */
private fun enclosedBy(ring: FloatArray, x: Float, y: Float): Boolean {
    var winding = 0
    val n = ring.size / 2
    for (i in 0 until n) {
        val j = (i + 1) % n
        val ax = ring[i * 2]; val ay = ring[i * 2 + 1]; val bx = ring[j * 2]; val by = ring[j * 2 + 1]
        val cross = (bx - ax) * (y - ay) - (x - ax) * (by - ay)
        if (ay <= y && by > y && cross > 0f) winding++ else if (ay > y && by <= y && cross < 0f) winding--
    }
    return winding != 0
}

/** How far ([x], [y]) is from the segment ([ax], [ay]) to ([bx], [by]). */
private fun pointGap(x: Float, y: Float, ax: Float, ay: Float, bx: Float, by: Float): Float {
    val vx = bx - ax
    val vy = by - ay
    val len2 = vx * vx + vy * vy
    if (len2 <= 1e-12f) return kotlin.math.hypot(ax - x, ay - y)
    val t = (((x - ax) * vx + (y - ay) * vy) / len2).coerceIn(0f, 1f)
    return kotlin.math.hypot(ax + vx * t - x, ay + vy * t - y)
}

/** How far apart two segments come: 0 where they cross. */
private fun segmentGap(ax: Float, ay: Float, bx: Float, by: Float, cx: Float, cy: Float, dx: Float, dy: Float): Float {
    fun side(ox: Float, oy: Float, px: Float, py: Float, qx: Float, qy: Float) = (px - ox) * (qy - oy) - (py - oy) * (qx - ox)
    val d1 = side(cx, cy, dx, dy, ax, ay)
    val d2 = side(cx, cy, dx, dy, bx, by)
    val d3 = side(ax, ay, bx, by, cx, cy)
    val d4 = side(ax, ay, bx, by, dx, dy)
    if (((d1 > 0f && d2 < 0f) || (d1 < 0f && d2 > 0f)) && ((d3 > 0f && d4 < 0f) || (d3 < 0f && d4 > 0f))) return 0f
    return minOf(minOf(pointGap(ax, ay, cx, cy, dx, dy), pointGap(bx, by, cx, cy, dx, dy)), minOf(pointGap(cx, cy, ax, ay, bx, by), pointGap(dx, dy, ax, ay, bx, by)))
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
