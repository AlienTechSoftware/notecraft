package com.alientechsoftware.notecraft.engine

/** A table cell's own look: its words' alignment (`l`, `c` or `r`) and the colour behind it. */
data class CellLook(val align: Char? = null, val shade: String? = null) {
    val bare get() = align == null && shade == null
}

/** A merged cell: its top-left cell, and how many rows and columns it takes in. */
data class CellSpan(val row: Int, val column: Int, val rows: Int, val columns: Int)

/**
 * How one table is laid out, kept in the page's metadata rather than in the table (the
 * engine's `page.columns`, `notecraft_model::tablecols`): its columns' widths in points (none
 * when never dragged), whether its borders are hidden, the cells given an alignment or a
 * colour of their own, and its merged cells. A cell is (row, column) with the heading as row 0.
 * The app keeps it on the table's block so it moves with the table, and writes the line again
 * from where the tables are when the page is saved.
 */
data class TableLook(
    val widths: List<Float> = emptyList(),
    val borderless: Boolean = false,
    val cells: Map<Pair<Int, Int>, CellLook> = emptyMap(),
    val spans: List<CellSpan> = emptyList(),
) {
    /** It says nothing the table wouldn't do anyway. */
    val bare get() = widths.isEmpty() && !borderless && cells.isEmpty() && spans.isEmpty()

    fun cell(row: Int, column: Int): CellLook? = cells[row to column]

    /**
     * The cells a [rows] by [columns] table shows, in reading order: each merged cell once, as
     * all the rows and columns it takes in, and every other cell by itself. A merge running past
     * the table's edge is cut at it; one that would cover a cell another merge has is left out.
     */
    fun places(rows: Int, columns: Int): List<CellSpan> {
        if (rows <= 0 || columns <= 0) return emptyList()
        val owner = Array(rows) { arrayOfNulls<CellSpan>(columns) }
        for (s in spans) {
            if (s.row !in 0 until rows || s.column !in 0 until columns) continue
            val area = CellSpan(s.row, s.column, s.rows.coerceIn(1, rows - s.row), s.columns.coerceIn(1, columns - s.column))
            if (area.rows == 1 && area.columns == 1) continue
            val taken = (area.row until area.row + area.rows).any { r -> (area.column until area.column + area.columns).any { c -> owner[r][c] != null } }
            if (taken) continue
            for (r in area.row until area.row + area.rows) for (c in area.column until area.column + area.columns) owner[r][c] = area
        }
        val out = ArrayList<CellSpan>(rows * columns)
        for (r in 0 until rows) {
            for (c in 0 until columns) {
                val o = owner[r][c]
                if (o == null) out += CellSpan(r, c, 1, 1) else if (o.row == r && o.column == c) out += o
            }
        }
        return out
    }

    /** [at] cells given the colour [shade] (one of the nine named colours), or none. */
    fun withShade(at: List<Pair<Int, Int>>, shade: String?): TableLook {
        val next = cells.toMutableMap()
        for (rc in at) {
            val cell = (next[rc] ?: CellLook()).copy(shade = shade)
            if (cell.bare) next.remove(rc) else next[rc] = cell
        }
        return copy(cells = next)
    }

    /** [at] cells' words set against the left, the centre or the right (`l`, `c`, `r`); left is the plain way. */
    fun withAlign(at: List<Pair<Int, Int>>, align: Char): TableLook {
        val next = cells.toMutableMap()
        for (rc in at) {
            val cell = (next[rc] ?: CellLook()).copy(align = align.takeIf { it == 'c' || it == 'r' })
            if (cell.bare) next.remove(rc) else next[rc] = cell
        }
        return copy(cells = next)
    }

    fun withBorders(hidden: Boolean) = copy(borderless = hidden)

    /** A row was put in at [at]: the rows from there on keep their looks, one lower. */
    fun rowInserted(at: Int) = copy(
        cells = cells.mapKeys { (rc, _) -> if (rc.first >= at) rc.first + 1 to rc.second else rc },
        spans = spans.map { s -> grow(s.row, s.rows, at).let { (r, h) -> s.copy(row = r, rows = h) } },
    )

    /** Row [at] was taken out: its cells' looks go, the rows after keep theirs, one higher. */
    fun rowRemoved(at: Int) = copy(
        cells = cells.filterKeys { it.first != at }.mapKeys { (rc, _) -> if (rc.first > at) rc.first - 1 to rc.second else rc },
        spans = spans.mapNotNull { s -> shrink(s.row, s.rows, at)?.let { (r, h) -> s.copy(row = r, rows = h) } }.filter { it.rows * it.columns > 1 },
    )

    /** A column was put in at [at], [width] points wide when the table's widths are kept. */
    fun columnInserted(at: Int, width: Float) = copy(
        widths = if (widths.isEmpty() || widths.size >= MAX_COLUMNS) widths else widths.toMutableList().apply { add(at.coerceIn(0, size), width.coerceIn(MIN_WIDTH, MAX_WIDTH)) },
        cells = cells.mapKeys { (rc, _) -> if (rc.second >= at) rc.first to rc.second + 1 else rc },
        spans = spans.map { s -> grow(s.column, s.columns, at).let { (c, w) -> s.copy(column = c, columns = w) } },
    )

    /** Column [at] was taken out, with its width and its cells' looks. */
    fun columnRemoved(at: Int) = copy(
        widths = if (at in widths.indices) widths.filterIndexed { i, _ -> i != at } else widths,
        cells = cells.filterKeys { it.second != at }.mapKeys { (rc, _) -> if (rc.second > at) rc.first to rc.second - 1 else rc },
        spans = spans.mapNotNull { s -> shrink(s.column, s.columns, at)?.let { (c, w) -> s.copy(column = c, columns = w) } }.filter { it.rows * it.columns > 1 },
    )

    companion object {
        const val MIN_WIDTH = 40f
        const val MAX_WIDTH = 900f
        private const val MAX_COLUMNS = 64
        private val COLOURS = setOf("purple", "blue", "teal", "green", "yellow", "orange", "red", "magenta", "gray")

        /** A merged run after a row or column was put in at [at]: one longer when [at] falls inside it. */
        private fun grow(start: Int, len: Int, at: Int): Pair<Int, Int> = when {
            at <= start -> start + 1 to len
            at < start + len -> start to len + 1
            else -> start to len
        }

        /** ... after row or column [at] went: one shorter when it took [at] in, gone when [at] was all it had. */
        private fun shrink(start: Int, len: Int, at: Int): Pair<Int, Int>? = when {
            at < start -> start - 1 to len
            at < start + len -> if (len > 1) start to len - 1 else null
            else -> start to len
        }

        /**
         * The page's line read into a look per table, by the table's place among the blocks:
         * `b:w,w,w` (with `!` for hidden borders, `b:!` alone), `b@r.c=a~colour,...` and
         * `b+r.c=RxC,...`, parts split by `;`. Anything that doesn't read is left out. As on the
         * desktop, a table's first widths (or borders), first cell looks and first merges that read
         * are the ones kept; a later part of the same kind for the same table is left out.
         */
        fun parse(line: String): Map<Int, TableLook> {
            val out = sortedMapOf<Int, TableLook>()
            fun at(block: Int) = out[block] ?: TableLook()
            val sized = HashSet<Int>()
            val styled = HashSet<Int>()
            val merged = HashSet<Int>()
            for (part in line.split(';').map { it.trim() }.filter { it.isNotEmpty() }) {
                when {
                    ':' !in part && '@' !in part && '+' in part -> {
                        val block = part.substringBefore('+').trim().toIntOrNull() ?: continue
                        if (block in merged) continue
                        val spans = part.substringAfter('+').split(',').mapNotNull { entry ->
                            val cell = entry.substringBefore('=', "").trim()
                            val size = entry.substringAfter('=', "").trim()
                            val r = cell.substringBefore('.').toIntOrNull() ?: return@mapNotNull null
                            val c = cell.substringAfter('.', "").toIntOrNull() ?: return@mapNotNull null
                            val h = size.substringBefore('x').toIntOrNull() ?: return@mapNotNull null
                            val w = size.substringAfter('x', "").toIntOrNull() ?: return@mapNotNull null
                            if (h >= 1 && w >= 1 && h * w > 1) CellSpan(r, c, h, w) else null
                        }
                        if (spans.isNotEmpty()) {
                            merged += block
                            out[block] = at(block).copy(spans = spans.sortedWith(compareBy({ it.row }, { it.column })))
                        }
                    }
                    ':' !in part && '@' in part -> {
                        val block = part.substringBefore('@').trim().toIntOrNull() ?: continue
                        if (block in styled) continue
                        val cells = part.substringAfter('@').split(',').mapNotNull { entry ->
                            val cell = entry.substringBefore('=', "").trim()
                            val what = entry.substringAfter('=', "")
                            val r = cell.substringBefore('.').toIntOrNull() ?: return@mapNotNull null
                            val c = cell.substringAfter('.', "").toIntOrNull() ?: return@mapNotNull null
                            val a = what.substringBefore('~').trim()
                            val shade = if ('~' in what) what.substringAfter('~').trim().lowercase().takeIf { it in COLOURS } ?: return@mapNotNull null else null
                            val align = if (a.isEmpty()) null else a.singleOrNull()?.takeIf { it in "lcr" } ?: return@mapNotNull null
                            CellLook(align, shade).takeIf { !it.bare }?.let { (r to c) to it }
                        }.toMap()
                        if (cells.isNotEmpty()) {
                            styled += block
                            out[block] = at(block).copy(cells = cells)
                        }
                    }
                    ':' in part -> {
                        val block = part.substringBefore(':').trim().toIntOrNull() ?: continue
                        if (block in sized) continue
                        var list = part.substringAfter(':').trimEnd()
                        val borderless = list.endsWith("!")
                        if (borderless) list = list.dropLast(1)
                        val widths = list.split(',').map { it.trim() }.filter { it.isNotEmpty() }.mapNotNull { it.toFloatOrNull()?.coerceIn(MIN_WIDTH, MAX_WIDTH) }.take(MAX_COLUMNS)
                        if (widths.isEmpty() && !borderless) continue
                        sized += block
                        out[block] = at(block).copy(widths = widths, borderless = borderless)
                    }
                }
            }
            return out
        }

        /** The looks written back as the page's line, tables in order; empty when none says anything. */
        fun write(looks: Map<Int, TableLook>): String {
            val parts = mutableListOf<String>()
            for ((block, l) in looks.toSortedMap()) {
                if (l.bare) continue
                if (l.widths.isNotEmpty() || l.borderless) {
                    parts += "$block:" + l.widths.joinToString(",") { Math.round(it).toString() } + if (l.borderless) "!" else ""
                }
                if (l.cells.isNotEmpty()) {
                    val list = l.cells.entries.sortedWith(compareBy({ it.key.first }, { it.key.second })).joinToString(",") { (rc, cell) ->
                        "${rc.first}.${rc.second}=" + (cell.align?.toString() ?: "") + (cell.shade?.let { "~$it" } ?: "")
                    }
                    parts += "$block@$list"
                }
                if (l.spans.isNotEmpty()) {
                    parts += "$block+" + l.spans.sortedWith(compareBy({ it.row }, { it.column })).joinToString(",") { "${it.row}.${it.column}=${it.rows}x${it.columns}" }
                }
            }
            return parts.joinToString("; ")
        }
    }
}
