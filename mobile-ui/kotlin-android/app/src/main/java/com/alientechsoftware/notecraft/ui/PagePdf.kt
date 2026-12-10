package com.alientechsoftware.notecraft.ui

import android.content.Context
import android.graphics.BitmapFactory
import android.graphics.pdf.PdfDocument
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Canvas
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.CanvasDrawScope
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.font.createFontFamilyResolver
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.sp
import com.alientechsoftware.notecraft.engine.Block
import com.alientechsoftware.notecraft.engine.InkStroke
import com.alientechsoftware.notecraft.engine.MathLayout
import com.alientechsoftware.notecraft.engine.TableLook
import java.io.File
import kotlin.math.ceil
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/**
 * Send > PDF: the open page as the page view lays it out, on A4 sheets.
 *
 * The words are measured by the same text code at the same width as on the phone, so lines wrap
 * where they wrap there and the ink stays on the words it was drawn over. The PDF is in the light
 * colours whatever the app's theme, as paper is. Words stay words (they can be found and copied
 * in the PDF); pictures go in as pictures. A sheet ends between two lines, rows or blocks where
 * it can, so nothing is cut in two.
 */
internal object PagePdf {
    /** A4, in PDF points (1/72 inch). */
    const val SHEET_WIDTH = 595
    const val SHEET_HEIGHT = 842

    /** The paper's top and bottom margins, in points. */
    const val MARGIN = 36f

    /** The most sheets one PDF has, so a runaway page cannot fill the phone. */
    const val MAX_SHEETS = 400

    /** A display equation's size, as the page view sets it (MathBlock): a fifth larger than the words. */
    const val MATH_SIZE = 18f

    /** A sent PDF is cleared from the cache a day after it was made. */
    private const val STALE_MILLIS = 24L * 60 * 60 * 1000

    /** The page needs more than [MAX_SHEETS] sheets: a PDF of it would leave the rest out, so none is made. */
    class TooLong : IllegalStateException("The page needs more than $MAX_SHEETS sheets.")

    /** What is drawn: the page's words and blocks, its date, its ink and its paper. */
    class Page(
        val title: String,
        val date: String?,
        val blocks: List<Block>,
        val strokes: List<InkStroke>,
        val paper: String,
        val pageColor: String?,
        /** The page's folder, where its pictures are. */
        val dir: String,
        /** Whether the page view shows code without its language (it does while it can be edited). */
        val editable: Boolean,
        /** Drawings' pictures, drawn beforehand by the engine (a drawing is SVG), by their file. */
        val drawings: Map<String, ImageBitmap> = emptyMap(),
        /** Display equations laid out beforehand by the engine, in the screen's pixels, by their TeX. */
        val maths: Map<String, MathLayout> = emptyMap(),
    )

    /**
     * Where each sheet ends, in points down the page: as far down as [height] allows, at the last
     * of [breaks] (places nothing is cut in two) that still fills at least half the sheet, and
     * otherwise right at the limit. The last sheet ends at [total].
     */
    fun sheetEnds(breaks: List<Float>, total: Float, height: Float): List<Float> {
        if (total <= 0f || height <= 0f) return listOf(max(total, 0f))
        val sorted = breaks.filter { it > 0f && it < total }.sorted()
        val ends = mutableListOf<Float>()
        var start = 0f
        while (total - start > height && ends.size < MAX_SHEETS - 1) {
            val limit = start + height
            val end = sorted.lastOrNull { it <= limit && it >= start + height / 2 } ?: limit
            ends += end
            start = end
        }
        ends += total
        return ends
    }

    /** Whether each sheet of [ends] holds no more than [height]: false when [sheetEnds] stopped at [MAX_SHEETS] with more to come. */
    fun fitsSheets(ends: List<Float>, height: Float): Boolean {
        var start = 0f
        for (end in ends) {
            if (end - start > height + 0.5f) return false
            start = end
        }
        return true
    }

    /**
     * How the page sits on the sheet: the scale that fits [across] points (everything on it) in,
     * and how far in from the sheet's left edge. A page that fits is centred so the words have the
     * same room on both sides (they sit 56 from the page's left edge and 18 from its right), as far
     * as what reaches past them still fits.
     */
    fun placement(width: Float, across: Float): Pair<Float, Float> {
        val fit = min(1f, SHEET_WIDTH / across)
        val left = if (fit < 1f) 0f else ((SHEET_WIDTH - width - 38f) / 2f).coerceIn(0f, max(0f, SHEET_WIDTH - across))
        return fit to left
    }

    /** Takes away what was sent more than a day before [now] from the send folder: the apps it went to have long read it. */
    fun clearStale(send: File, now: Long) {
        send.listFiles()?.forEach { if (now - it.lastModified() > STALE_MILLIS) it.deleteRecursively() }
    }

    /** The PDF's file name: the page's title without the characters file names can't hold. */
    fun fileName(title: String): String {
        val clean = title.map { if (it < ' ' || it in "\\/:*?\"<>|") ' ' else it }.joinToString("")
            .replace(Regex("\\s+"), " ").trim().trim('.').take(80).trim()
        return (clean.ifEmpty { "Untitled page" }) + ".pdf"
    }

    /**
     * Writes [page] to [out], laid out [width] points wide (the page view's width) with the
     * phone's [fontScale]; [pixelsPerPoint] is the screen's, which sets a picture's natural size.
     * Answers the number of sheets; throws [TooLong] for a page that needs more than [MAX_SHEETS].
     */
    fun write(context: Context, page: Page, width: Float, fontScale: Float, pixelsPerPoint: Float, out: File): Int {
        val density = Density(1f, fontScale)
        // Words are measured in the screen's pixels, as the page view measures them: at one pixel
        // a point, rounding makes each glyph a little wider and lines break sooner than on screen.
        val pixels = Density(pixelsPerPoint, fontScale)
        val measurer = TextMeasurer(createFontFamilyResolver(context), pixels, LayoutDirection.Ltr)
        val laid = Layout(context, page, width, measurer, pixels).apply { build() }
        val inkBottom = page.strokes.maxOfOrNull { s -> s.ys().maxOrNull()?.plus(s.width) ?: 0f } ?: 0f
        val inkRight = page.strokes.maxOfOrNull { s -> s.xs().maxOrNull()?.plus(s.width) ?: 0f } ?: 0f
        val total = max(laid.bottom, inkBottom)
        // A page wider than the paper is drawn smaller until it fits across.
        val (fit, left) = placement(width, max(max(width, laid.right), inkRight))
        val room = (SHEET_HEIGHT - 2 * MARGIN) / fit
        val ends = sheetEnds(laid.breaks, total, room)
        if (!fitsSheets(ends, room)) throw TooLong()
        val background = NoteColors.pageTint(page.pageColor, false, LightChrome.page)
        val paths = InkPaths()
        val pens = page.strokes.filter { !it.highlighter }
        val highlighters = page.strokes.filter { it.highlighter }
        val doc = PdfDocument()
        try {
            var start = 0f
            for ((i, end) in ends.withIndex()) {
                val sheet = doc.startPage(PdfDocument.PageInfo.Builder(SHEET_WIDTH, SHEET_HEIGHT, i + 1).create())
                CanvasDrawScope().draw(density, LayoutDirection.Ltr, Canvas(sheet.canvas), Size(SHEET_WIDTH.toFloat(), SHEET_HEIGHT.toFloat())) {
                    drawRect(background)
                    translate(left, MARGIN) {
                        scale(fit, fit, pivot = Offset.Zero) {
                            translate(0f, -start) {
                                val l = -left / fit
                                val r = (SHEET_WIDTH - left) / fit
                                // The paper's lines fill the sheet, as they fill the page view
                                // below its last line; what is on the page stops where the sheet ends.
                                clipRect(l, start, r, start + room) { paperLines(page.paper, l, r, start, start + room) }
                                clipRect(l, start, r, end) {
                                    paintInk(highlighters, paths, dark = false)
                                    for (p in laid.pieces) if (p.bottom > start && p.top < end) p.draw(this)
                                    paintInk(pens, paths, dark = false)
                                }
                            }
                        }
                    }
                }
                doc.finishPage(sheet)
                start = end
            }
            out.parentFile?.mkdirs()
            out.outputStream().use { doc.writeTo(it) }
        } finally {
            doc.close()
        }
        return ends.size
    }

    private fun InkStroke.ys(): List<Float> =
        if (outline.size >= 6) outline.filterIndexed { i, _ -> i % 2 == 1 } else dabs.filterIndexed { i, _ -> i % 3 == 1 }

    private fun InkStroke.xs(): List<Float> =
        if (outline.size >= 6) outline.filterIndexed { i, _ -> i % 2 == 0 } else dabs.filterIndexed { i, _ -> i % 3 == 0 }

    /** The page's rule or grid lines, at the page view's spacings, from [top] to [bottom]. */
    private fun DrawScope.paperLines(paper: String, left: Float, right: Float, top: Float, bottom: Float) {
        val step = when (paper) {
            "narrow" -> 16f
            "college" -> 20f
            "standard", "grid-large", "craft-lines", "craft-grid" -> 24f
            "wide", "grid-huge" -> 32f
            "grid-small" -> 12f
            "grid-medium" -> 18f
            else -> return
        }
        val grid = paper.startsWith("grid") || paper == "craft-grid"
        val craft = paper.startsWith("craft")
        val colour = LightChrome.paperLine
        var i = max(1, (top / step).toInt())
        while (i * step < bottom) {
            val y = i * step
            drawLine(colour, Offset(left, y), Offset(right, y), strokeWidth = if (craft && i % 5 == 0) 2f else 1f)
            i++
        }
        if (grid) {
            var j = 1
            while (j * step < right) {
                val x = j * step
                drawLine(colour, Offset(x, top), Offset(x, bottom), strokeWidth = if (craft && j % 5 == 0) 2f else 1f)
                j++
            }
        }
    }

    /** Something drawn between [top] and [bottom] (points down the page). */
    private class Piece(val top: Float, val bottom: Float, val draw: DrawScope.() -> Unit)

    /** Words measured in the screen's pixels ([k] a point), sized here in points. */
    private class Words(val result: TextLayoutResult, val k: Float) {
        val height get() = result.size.height / k
        val lineCount get() = result.lineCount
        fun lineTop(line: Int) = result.getLineTop(line) / k
    }

    private fun DrawScope.drawWords(words: Words, x: Float, y: Float) =
        translate(x, y) { scale(1f / words.k, 1f / words.k, pivot = Offset.Zero) { drawText(words.result) } }

    /** The page laid out as the page view lays it out (PageScreen: PageHeader, TextBox, BlockView). */
    private class Layout(
        val context: Context,
        val page: Page,
        val width: Float,
        val measurer: TextMeasurer,
        /** The screen's: [Density.density] pixels a point. */
        val density: Density,
    ) {
        val c = LightChrome
        val k = density.density
        val pieces = mutableListOf<Piece>()
        val breaks = mutableListOf<Float>()
        var bottom = 0f
        var right = 0f

        private fun piece(top: Float, bottom: Float, draw: DrawScope.() -> Unit) {
            pieces += Piece(top, bottom, draw)
        }

        private fun measure(text: AnnotatedString, style: TextStyle, maxWidth: Float, fixed: Boolean = false, oneLine: Boolean = false): Words {
            val w = max(1, (maxWidth * k).roundToInt())
            return Words(
                measurer.measure(
                    text, style,
                    overflow = TextOverflow.Clip,
                    softWrap = !oneLine,
                    maxLines = if (oneLine) 1 else Int.MAX_VALUE,
                    constraints = if (fixed) Constraints.fixedWidth(w) else Constraints(maxWidth = w),
                    density = density,
                ),
                k,
            )
        }

        private fun lineHeight(style: TextStyle) = style.lineHeight.value * density.fontScale

        fun build() {
            var y = header()
            // The text box: 36 under the header, its bar, then the blocks 56 in from the left.
            y += 36f + 12f
            val x0 = 56f
            val w = width - 74f
            breaks += y
            for ((i, block) in page.blocks.withIndex()) {
                if (block.isInk || (i == 0 && page.date != null)) continue
                y = block(block, x0, w, y)
                breaks += y
            }
            bottom = y + 10f
            right = max(right, width)
        }

        /** The title on its rule and the date under it (PageHeader); answers where it ends. */
        private fun header(): Float {
            val headerWidth = min(width - 54f, 336f)
            val title = measure(AnnotatedString(page.title), TextStyle(fontSize = 28.sp, fontWeight = FontWeight.Light, color = c.pageText), headerWidth - 19f, oneLine = true)
            val titleTop = 50f
            val rule = titleTop + title.height + 2f
            piece(titleTop, rule + 1f) {
                drawWords(title, 57f, titleTop)
                drawRect(c.rule, Offset(42f, rule), Size(headerWidth, 1f))
            }
            var end = rule + 1f
            val date = page.date ?: return end
            val cut = date.lastIndexOf(", ")
            val dateStyle = TextStyle(fontSize = 14.sp, color = c.dateText)
            val day = measure(AnnotatedString(if (cut > 0) date.substring(0, cut) else date), dateStyle, 208f, oneLine = true)
            val time = if (cut > 0) measure(AnnotatedString(date.substring(cut + 2)), dateStyle, headerWidth - 223f, oneLine = true) else null
            val top = end + 5f
            end = top + max(day.height, time?.height ?: 0f)
            piece(top, end) {
                drawWords(day, 57f, top)
                if (time != null) drawWords(time, 57f + 208f, top)
            }
            return end
        }

        /** One block at [top], [x0] in and [w] wide (BlockView); answers where it ends. */
        private fun block(block: Block, x0: Float, w: Float, top: Float): Float = when (block.kind) {
            "heading", "paragraph", "item", "quote" -> textBlock(block, x0, w, top + if (block.kind == "heading") 8f else 0f)
            "code" -> code(if (page.editable) "" else block.lang, block.text, x0, w, top)
            // As the page view shows it: drawn in the KaTeX faces, or its TeX when it couldn't be laid out.
            "math" -> page.maths[block.text]?.let { formula(it, x0, w, top) } ?: code("maths (TeX)", block.text, x0, w, top)
            "rule" -> {
                piece(top, top + 21f) { drawRect(c.rule, Offset(x0, top + 10f), Size(w, 1f)) }
                top + 21f
            }
            "table" -> table(block, x0, top)
            "image" -> picture(block, x0, w, top)
            "drawing" -> picture(block, x0, w, top, page.drawings[block.svg], "drawing")
            else -> top
        }

        private fun textBlock(block: Block, x0: Float, w: Float, top: Float): Float {
            val style = textStyleOf(block, c)
            val line = lineHeight(style)
            val colour = style.color
            var x = x0
            val marks = mutableListOf<DrawScope.() -> Unit>()
            if (block.kind == "item") x += 24f * block.depth
            if (block.task != null) {
                val at = x
                val done = block.task == true
                marks.add { todo(done, at, top, line) }
                x += 24f
            }
            block.tag?.let { tag ->
                val (symbol, tint) = tagLook(tag)
                val s = measure(AnnotatedString(symbol), TextStyle(fontSize = 14.sp, fontWeight = FontWeight.Bold, color = tint), 19f, fixed = true, oneLine = true)
                val at = x
                marks.add { drawWords(s, at, top + (line - s.height) / 2f) }
                x += 24f
            }
            if (block.kind == "item" && block.task == null) {
                val at = x
                if (block.ordered) {
                    val n = measure(AnnotatedString("${block.number}."), style.copy(textAlign = TextAlign.Start), 19f, fixed = true)
                    marks.add { drawWords(n, at, top) }
                } else {
                    val ring = block.depth % 2 == 1
                    marks.add {
                        val centre = Offset(at + 6f, top + line / 2f)
                        if (ring) drawCircle(colour, 2.5f, centre, style = Stroke(1f)) else drawCircle(colour, 3f, centre)
                    }
                }
                x += 19f
            }
            if (block.kind == "quote") {
                val at = x
                marks.add { drawRect(c.rule, Offset(at, top), Size(3f, line)) }
                x += 13f
            }
            val text = measure(annotate(block.spans), style, x0 + w - x, fixed = true)
            val end = top + max(text.height, line)
            for (i in 1 until text.lineCount) breaks += top + text.lineTop(i)
            val at = x
            piece(top, end) {
                marks.forEach { it() }
                drawWords(text, at, top)
            }
            return end
        }

        /** A to-do's round box, empty or filled with a tick (TodoCircle). */
        private fun DrawScope.todo(done: Boolean, x: Float, top: Float, line: Float) {
            val centre = Offset(x + 9.5f, top + line / 2f)
            if (!done) {
                drawCircle(c.muted, 8.75f, centre, style = Stroke(1.5f))
                return
            }
            drawCircle(c.accent, 9.5f, centre)
            // The tick icon's path (5,12 10,17 19,7 on 24), 13 across.
            val k = 13f / 24f
            val o = Offset(centre.x - 6.5f, centre.y - 6.5f)
            val tick = Path().apply {
                moveTo(o.x + 5f * k, o.y + 12f * k)
                lineTo(o.x + 10f * k, o.y + 17f * k)
                lineTo(o.x + 19f * k, o.y + 7f * k)
            }
            drawPath(tick, Color.White, style = Stroke(1.6f * k, cap = StrokeCap.Round, join = StrokeJoin.Round))
        }

        /** Code or maths on a grey ground, with its language over it when the page view shows one. */
        private fun code(label: String, text: String, x0: Float, w: Float, top: Float): Float {
            val inner = w - 20f
            val head = if (label.isNotBlank()) measure(AnnotatedString(label), TextStyle(fontSize = 11.sp, color = c.muted), inner) else null
            val body = measure(AnnotatedString(text), TextStyle(fontFamily = FontFamily.Monospace, fontSize = 14.sp, color = c.pageText), inner)
            val boxTop = top + 4f
            val headHeight = head?.height ?: 0f
            val boxBottom = boxTop + 20f + headHeight + body.height
            piece(boxTop, boxBottom) {
                drawRect(c.menuSelected, Offset(x0, boxTop), Size(w, boxBottom - boxTop))
                if (head != null) drawWords(head, x0 + 10f, boxTop + 10f)
                drawWords(body, x0 + 10f, boxTop + 10f + headHeight)
            }
            for (i in 1 until body.lineCount) breaks += boxTop + 10f + headHeight + body.lineTop(i)
            return boxBottom + 4f
        }

        /** A display equation as the page view sets it (MathBlock): centred, 6 above and below. */
        private fun formula(layout: MathLayout, x0: Float, w: Float, top: Float): Float {
            val fw = layout.width / k
            val fh = layout.height / k
            // Wider than the page: from its left edge, as the page view starts it.
            val left = if (fw <= w) x0 + (w - fw) / 2f else x0
            val y = top + 6f
            val ink = c.pageText.toArgb()
            piece(y, y + fh) {
                translate(left, y) { scale(1f / k, 1f / k, pivot = Offset.Zero) { drawIntoCanvas { drawMath(it.nativeCanvas, layout, ink, context) } } }
            }
            right = max(right, left + fw + 18f)
            return y + fh + 6f
        }

        /**
         * A table as the page view lays it out (TableBlock, TableGrid): its columns as wide as there
         * (the desktop's widths where it has them), each merged cell once over what it takes in, the
         * cells' colours and alignments, and no rules when its borders are hidden. A row is as tall
         * as its tallest cell; a merged cell taller than its rows makes the last of them taller.
         */
        private fun table(block: Block, x0: Float, top: Float): Float {
            val shown = if (TableEdit.tooLargeToShow(block)) TableEdit.preview(block) else block
            val grid = TableEdit.grid(shown)
            val look = block.look
            val widths = columnWidths(grid, measurer, density).mapIndexed { i, w -> look?.widths?.getOrNull(i) ?: w }
            val rows = grid.size
            val columns = widths.size
            val places = (look ?: TableLook()).places(rows, columns)
            val x = FloatArray(columns + 1).also { for (i in 0 until columns) it[i + 1] = it[i] + widths[i] }
            val ruled = look?.borderless != true
            val cells = places.map { p ->
                val align = when (look?.cell(p.row, p.column)?.align) {
                    'c' -> TextAlign.Center
                    'r' -> TextAlign.End
                    else -> TextAlign.Start
                }
                val style = TextStyle(fontSize = 15.sp, fontWeight = if (p.row == 0) FontWeight.Bold else null, color = c.pageText, textAlign = align)
                measure(annotate(grid[p.row][p.column]), style, x[p.column + p.columns] - x[p.column] - 12f, fixed = true)
            }
            val heights = FloatArray(rows)
            places.forEachIndexed { i, p -> if (p.rows == 1) heights[p.row] = max(heights[p.row], cells[i].height + 12f) }
            places.forEachIndexed { i, p ->
                if (p.rows > 1) {
                    var have = 0f
                    for (r in p.row until p.row + p.rows) have += heights[r]
                    val need = cells[i].height + 12f
                    if (need > have) heights[p.row + p.rows - 1] += need - have
                }
            }
            val tableTop = top + 4f
            val y = FloatArray(rows + 1).also { it[0] = tableTop; for (r in 0 until rows) it[r + 1] = it[r] + heights[r] }
            // Each row's cells (a merged cell with its first row); a sheet ends only after a row no merge runs on past.
            val byRow = places.indices.groupBy { places[it].row }
            val runsOn = BooleanArray(rows)
            for (p in places) for (r in p.row until p.row + p.rows - 1) runsOn[r] = true
            for (r in 0 until rows) {
                val starting = byRow[r].orEmpty()
                val bottom = starting.maxOfOrNull { y[places[it].row + places[it].rows] } ?: y[r + 1]
                piece(y[r], max(bottom, y[r + 1])) {
                    for (i in starting) {
                        val p = places[i]
                        val at = Offset(x0 + x[p.column], y[p.row])
                        val size = Size(x[p.column + p.columns] - x[p.column], y[p.row + p.rows] - y[p.row])
                        look?.cell(p.row, p.column)?.shade?.let { drawRect(NoteColors.cellShade(it, false, c.page), at, size) }
                        if (ruled) drawRect(c.rule, Offset(at.x + 0.25f, at.y + 0.25f), Size(size.width - 0.5f, size.height - 0.5f), style = Stroke(0.5f))
                        drawWords(cells[i], at.x + 6f, at.y + 6f)
                    }
                }
                if (!runsOn[r]) breaks += y[r + 1]
            }
            val tableBottom = y[rows]
            if (ruled) {
                piece(tableTop, tableBottom) {
                    drawRect(c.rule, Offset(x0 + 0.5f, tableTop + 0.5f), Size(x[columns] - 1f, tableBottom - tableTop - 1f), style = Stroke(1f))
                }
            }
            right = max(right, x0 + x[columns] + 18f)
            return tableBottom + 4f
        }

        /**
         * A picture kept in the page's folder (or a drawing's, given as [drawing]), as wide as the
         * page view shows it (ImageBlock, DrawingBlock); its alt text when it can't be read.
         */
        private fun picture(block: Block, x0: Float, w: Float, top: Float, drawing: ImageBitmap? = null, kind: String = "picture"): Float {
            // A picture's own width is the file's, before it was decoded smaller; a drawing's is as drawn.
            val (bitmap, ownWidth) = if (kind == "drawing") (drawing to (drawing?.width ?: 0)) else (loadPicture(page.dir, block.src) ?: (null to 0))
            if (bitmap == null) {
                val alt = measure(AnnotatedString(if (block.alt.isNotBlank()) "[$kind: ${block.alt}]" else "[$kind]"), TextStyle(fontSize = 14.sp, color = c.muted), w)
                piece(top, top + alt.height) { drawWords(alt, x0, top) }
                return top + alt.height
            }
            // As the page view shows it (ImageBlock, DrawingBlock): the width it was given, else its
            // own size, and never wider than the page.
            val natural = ownWidth / k
            val wanted = block.width?.toFloat()?.takeIf { kind == "picture" } ?: natural
            val shown = minOf(wanted, w)
            val height = shown * bitmap.height / max(1, bitmap.width)
            val y = top + 4f
            piece(y, y + height) {
                drawImage(bitmap, dstOffset = androidx.compose.ui.unit.IntOffset(x0.toInt(), y.toInt()), dstSize = IntSize(ceil(shown).toInt(), ceil(height).toInt()))
            }
            return y + height + 4f
        }
    }

    /**
     * A picture from the page's own folder, no larger than the page view decodes it, and the file's
     * own width in pixels; null when it can't be read.
     */
    private fun loadPicture(dir: String, src: String): Pair<ImageBitmap, Int>? = runCatching {
        val file = pageFile(dir, src) ?: return@runCatching null
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(file.path, bounds)
        var sample = 1
        while (bounds.outWidth / sample > 2048 || bounds.outHeight / sample > 2048) sample *= 2
        BitmapFactory.decodeFile(file.path, BitmapFactory.Options().apply { inSampleSize = sample })?.asImageBitmap()?.let { it to bounds.outWidth }
    }.getOrNull()
}
