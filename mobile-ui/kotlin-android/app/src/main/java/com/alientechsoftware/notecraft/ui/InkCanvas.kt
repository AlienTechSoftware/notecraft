package com.alientechsoftware.notecraft.ui

import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerInputChange
import androidx.compose.ui.input.pointer.PointerType
import androidx.compose.ui.input.pointer.pointerInput
import com.alientechsoftware.notecraft.engine.InkStroke
import com.alientechsoftware.notecraft.engine.Nib
import java.util.IdentityHashMap

/** The DRAW tab's eraser, beside the pens' places on the rack. */
const val ERASER = -1

/** The DRAW tab's lasso: draw round strokes to choose them, then drag or delete them. */
const val LASSO = -2

/** How near the eraser has to come to a stroke, in points, beyond the stroke's own half width. */
private const val ERASER_REACH = 8f

/** Each stroke's outline as a path in page points, made once: strokes do not change once drawn. */
class InkPaths {
    private val made = IdentityHashMap<InkStroke, Path>()
    private var syncedLayer: InkLayer? = null
    private var syncedRevision = -1

    /**
     * Lets go of the paths of strokes no longer on [layer] (rubbed out, moved, undone), once per
     * change to it. A stroke that comes back (Redo, Undo) gets its path made again.
     */
    fun sync(layer: InkLayer) {
        if (layer === syncedLayer && layer.revision == syncedRevision) return
        syncedLayer = layer
        syncedRevision = layer.revision
        if (made.isEmpty()) return
        val shown = IdentityHashMap<InkStroke, Unit>(layer.strokes.size * 2)
        for (s in layer.strokes) shown[s] = Unit
        made.keys.retainAll(shown.keys)
    }

    fun of(stroke: InkStroke): Path = made.getOrPut(stroke) {
        Path().apply {
            val o = stroke.outline
            if (o.size >= 6) {
                moveTo(o[0], o[1])
                var i = 2
                while (i + 1 < o.size) { lineTo(o[i], o[i + 1]); i += 2 }
                close()
            }
        }
    }
}

internal fun inkColour(stroke: String, dark: Boolean, highlighter: Boolean): Color {
    val base = parseColour(stroke) ?: Color(0xFF202020)
    // On a dark page dark ink is shown light, as the text colours are; highlighters keep theirs.
    val shown = if (dark && !highlighter) readableOnDark(base) else base
    return if (highlighter) shown.copy(alpha = 0.4f) else shown
}

/** Paints [strokes] (page points) scaled to the layout's density, [by] points over. */
internal fun DrawScope.paintInk(strokes: List<InkStroke>, paths: InkPaths, dark: Boolean, by: Offset = Offset.Zero) {
    scale(density, density, pivot = Offset.Zero) {
        if (by != Offset.Zero) {
            translate(by.x, by.y) { for (s in strokes) paintOne(s, paths, dark) }
            return@scale
        }
        for (s in strokes) {
            val colour = inkColour(s.colour, dark, s.highlighter)
            if (s.outline.size >= 6) {
                drawPath(paths.of(s), colour)
            } else {
                // No outline (the bridge could not make one): the readings joined by a line.
                drawPolyline(s.dabs, colour, s.width)
            }
        }
    }
}

private fun DrawScope.paintOne(s: InkStroke, paths: InkPaths, dark: Boolean) {
    val colour = inkColour(s.colour, dark, s.highlighter)
    if (s.outline.size >= 6) drawPath(paths.of(s), colour) else drawPolyline(s.dabs, colour, s.width)
}

private fun DrawScope.drawPolyline(dabs: FloatArray, colour: Color, width: Float) = drawPolyline(dabs.size, { dabs[it] }, colour, width)

private fun DrawScope.drawPolyline(size: Int, at: (Int) -> Float, colour: Color, width: Float) {
    if (size < 3) return
    val path = Path().apply {
        moveTo(at(0), at(1))
        var i = 3
        while (i + 1 < size) { lineTo(at(i), at(i + 1)); i += 3 }
        if (size == 3) lineTo(at(0) + 0.01f, at(1))
    }
    drawPath(path, colour, style = Stroke(width = width, cap = StrokeCap.Round, join = StrokeJoin.Round))
}

/** Highlighter strokes, under the page's words (chosen ones being dragged where the finger is). */
fun Modifier.inkUnder(layer: InkLayer?, paths: InkPaths, dark: Boolean): Modifier = if (layer == null) this else drawBehind {
    layer.revision
    paths.sync(layer)
    val moving = layer.dragging.takeIf { it != Offset.Zero }?.let { layer.chosen.toSet() }.orEmpty()
    paintInk(layer.strokes.filter { it.highlighter && it !in moving }, paths, dark)
    if (moving.isNotEmpty()) paintInk(moving.filter { it.highlighter }, paths, dark, layer.dragging)
}

/** Pen strokes over the page's words, and the stroke being drawn now. */
fun Modifier.inkOver(layer: InkLayer?, paths: InkPaths, dark: Boolean, nib: Nib?, accent: Color = Color(0xFF7A45B8)): Modifier = if (layer == null) this else drawWithContent {
    drawContent()
    layer.revision
    paths.sync(layer)
    val moving = layer.dragging.takeIf { it != Offset.Zero }?.let { layer.chosen.toSet() }.orEmpty()
    paintInk(layer.strokes.filter { !it.highlighter && it !in moving }, paths, dark)
    if (moving.isNotEmpty()) paintInk(moving.filter { !it.highlighter }, paths, dark, layer.dragging)
    // The lasso being drawn, and the box round what it chose.
    layer.loopRevision
    val dash = androidx.compose.ui.graphics.PathEffect.dashPathEffect(floatArrayOf(4f, 4f))
    scale(density, density, pivot = Offset.Zero) {
        val ring = layer.loop
        if (ring != null && ring.size >= 4) {
            val path = Path().apply {
                moveTo(ring[0], ring[1])
                var i = 2
                while (i + 1 < ring.size) { lineTo(ring[i], ring[i + 1]); i += 2 }
            }
            drawPath(path, accent, style = Stroke(width = 1.2f, pathEffect = dash))
        }
        layer.chosenBounds()?.let { box ->
            val b = box.translate(layer.dragging).inflate(4f)
            drawRect(accent, b.topLeft, b.size, style = Stroke(width = 1.2f, pathEffect = dash))
        }
    }
    layer.liveRevision
    val live = layer.live
    if (live != null && nib != null) {
        scale(density, density, pivot = Offset.Zero) {
            drawPolyline(live.size, { live[it] }, inkColour(nib.colour, dark, nib.tool == "highlighter"), nib.width)
        }
    }
}

/**
 * With a pen or the eraser picked, one finger or the stylus draws or rubs out on the page
 * instead of scrolling it or placing the caret; two fingers still zoom and move it. Positions
 * are in page points (the layout's own density, so the same at every zoom).
 */
fun Modifier.inkInput(layer: InkLayer?, tool: Int?, onStroke: (InkStroke, Any) -> Unit, onErased: () -> Unit): Modifier {
    if (layer == null || tool == null || !layer.canDraw) return this
    val nib = InkLayer.RACK.getOrNull(tool)
    // A pen given another colour or width starts a new gesture with it.
    return pointerInput(layer, tool, nib) {
        fun pressure(c: PointerInputChange) = if (c.type == PointerType.Stylus) c.pressure.coerceIn(0f, 1f) else 1f
        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
            down.consume()
            val k = density
            if (tool == LASSO) {
                val at = Offset(down.position.x / k, down.position.y / k)
                // A drag that starts on the chosen strokes moves them; any other draws a new lasso.
                val box = layer.chosenBounds()?.inflate(8f)
                if (box != null && box.contains(at)) {
                    while (true) {
                        val event = awaitPointerEvent(PointerEventPass.Initial)
                        // A second finger makes it a pinch: the strokes stay where they were.
                        if (event.changes.count { it.pressed } >= 2) {
                            layer.cancelDrag()
                            return@awaitEachGesture
                        }
                        val c = event.changes.firstOrNull { it.id == down.id } ?: break
                        layer.dragBy((c.position - c.previousPosition) / k)
                        c.consume()
                        if (!c.pressed) break
                    }
                    layer.dropChosen()
                    onErased()
                    return@awaitEachGesture
                }
                val ring = layer.startLoop()
                ring.add(at.x); ring.add(at.y)
                while (true) {
                    val event = awaitPointerEvent(PointerEventPass.Initial)
                    if (event.changes.count { it.pressed } >= 2) break
                    val c = event.changes.firstOrNull { it.id == down.id } ?: break
                    ring.add(c.position.x / k); ring.add(c.position.y / k)
                    c.consume()
                    layer.loopMoved()
                    if (!c.pressed) break
                }
                layer.endLoop()
                return@awaitEachGesture
            }
            if (tool == ERASER) {
                layer.startRub()
                var x = down.position.x / k
                var y = down.position.y / k
                var gone = layer.eraseAt(x, y, ERASER_REACH)
                // The eraser takes what it passes over between one reading and the next, not only
                // what is under each reading, so a quick rub misses nothing.
                fun rubTo(to: Offset) {
                    val nx = to.x / k
                    val ny = to.y / k
                    gone = layer.eraseAlong(x, y, nx, ny, ERASER_REACH) || gone
                    x = nx
                    y = ny
                }
                while (true) {
                    val event = awaitPointerEvent(PointerEventPass.Initial)
                    if (event.changes.count { it.pressed } >= 2) break
                    val c = event.changes.firstOrNull { it.id == down.id } ?: break
                    for (h in c.historical) rubTo(h.position)
                    rubTo(c.position)
                    c.consume()
                    if (!c.pressed) break
                }
                layer.endRub()
                if (gone) onErased()
                return@awaitEachGesture
            }
            if (nib == null) return@awaitEachGesture
            val points = layer.startLive()
            fun add(x: Float, y: Float, p: Float) { points.add(x / k); points.add(y / k); points.add(p) }
            var handed = false
            try {
                add(down.position.x, down.position.y, pressure(down))
                while (true) {
                    val event = awaitPointerEvent(PointerEventPass.Initial)
                    // A second finger makes it a pinch, not a stroke.
                    if (event.changes.count { it.pressed } >= 2) {
                        layer.endLive(points)
                        return@awaitEachGesture
                    }
                    val c = event.changes.firstOrNull { it.id == down.id } ?: break
                    for (h in c.historical) add(h.position.x, h.position.y, pressure(c))
                    add(c.position.x, c.position.y, pressure(c))
                    c.consume()
                    layer.liveMoved()
                    if (!c.pressed) break
                }
                onStroke(InkStroke(nib.tool, nib.colour, nib.width, 1f, points.toFloatArray(), FloatArray(0)), points)
                handed = true
            } finally {
                // A gesture cut short (the pen or the page changed under it) leaves no line behind;
                // a stroke handed on keeps its line until the finished stroke is there.
                if (!handed) layer.endLive(points)
            }
        }
    }
}
