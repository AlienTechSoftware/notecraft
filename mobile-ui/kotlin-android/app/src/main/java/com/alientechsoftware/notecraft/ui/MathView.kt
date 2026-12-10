package com.alientechsoftware.notecraft.ui

import android.content.Context
import android.graphics.DashPathEffect
import android.graphics.Paint
import android.graphics.Typeface
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import com.alientechsoftware.notecraft.engine.MathLayout
import com.alientechsoftware.notecraft.engine.MathShape

/** The KaTeX faces the app ships (`assets/katex`), loaded once each; null for one it doesn't have. */
object KatexFaces {
    private val loaded = HashMap<String, Typeface?>()

    fun of(context: Context, face: String): Typeface? = synchronized(loaded) {
        loaded.getOrPut(face) { runCatching { Typeface.createFromAsset(context.assets, "katex/KaTeX_$face.ttf") }.getOrNull() }
    }
}

/** `#rrggbbaa` as a colour, or [fallback]. */
private fun mathColour(hex: String?, fallback: Int): Int {
    val h = hex?.removePrefix("#") ?: return fallback
    val v = h.toLongOrNull(16) ?: return fallback
    return when (h.length) {
        8 -> ((v and 0xFF) shl 24 or (v shr 8)).toInt()
        6 -> (0xFF000000 or v).toInt()
        else -> fallback
    }
}

/**
 * A formula as the engine laid it out, drawn in the KaTeX faces in [colour] (shapes that chose
 * a colour keep it). [tex] is what a screen reader hears.
 */
@Composable
fun MathFormula(layout: MathLayout, colour: Color, tex: String, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val density = LocalDensity.current
    val ink = colour.toArgb()
    Canvas(modifier.size(with(density) { layout.width.toDp() }, with(density) { layout.height.toDp() }).semantics { contentDescription = tex }) {
        drawIntoCanvas { canvas ->
            val c = canvas.nativeCanvas
            val paint = Paint(Paint.ANTI_ALIAS_FLAG)
            for (s in layout.shapes) {
                paint.reset()
                paint.isAntiAlias = true
                paint.color = mathColour(s.colour, ink)
                when (s) {
                    is MathShape.Glyph -> {
                        paint.typeface = KatexFaces.of(context, s.face) ?: Typeface.SERIF
                        paint.textSize = s.size
                        c.drawText(s.ch, s.x, s.y, paint)
                    }
                    is MathShape.Text -> {
                        paint.typeface = if (s.italic) Typeface.create(Typeface.SERIF, Typeface.ITALIC) else Typeface.SERIF
                        paint.textSize = s.size
                        c.drawText(s.text, s.x, s.y, paint)
                    }
                    is MathShape.Line -> {
                        paint.style = Paint.Style.STROKE
                        paint.strokeWidth = s.width.coerceAtLeast(1f)
                        if (s.dashed) paint.pathEffect = DashPathEffect(floatArrayOf(4f, 3f), 0f)
                        c.drawLine(s.x1, s.y1, s.x2, s.y2, paint)
                    }
                    is MathShape.Box -> c.drawRect(s.x, s.y, s.x + s.width, s.y + s.height, paint)
                    is MathShape.Outline -> {
                        val path = android.graphics.Path()
                        for (step in s.steps) {
                            val n = step.drop(1).map { (it as? Float ?: 0f) }
                            when (step.firstOrNull()) {
                                "M" -> if (n.size >= 2) path.moveTo(s.x + n[0], s.y + n[1])
                                "L" -> if (n.size >= 2) path.lineTo(s.x + n[0], s.y + n[1])
                                "Q" -> if (n.size >= 4) path.quadTo(s.x + n[0], s.y + n[1], s.x + n[2], s.y + n[3])
                                "C" -> if (n.size >= 6) path.cubicTo(s.x + n[0], s.y + n[1], s.x + n[2], s.y + n[3], s.x + n[4], s.y + n[5])
                                "Z" -> path.close()
                            }
                        }
                        paint.style = if (s.fill) Paint.Style.FILL else Paint.Style.STROKE
                        if (!s.fill) paint.strokeWidth = s.width.coerceAtLeast(1f)
                        c.drawPath(path, paint)
                    }
                }
            }
        }
    }
}
