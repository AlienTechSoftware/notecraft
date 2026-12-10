package com.alientechsoftware.notecraft.ui

import com.alientechsoftware.notecraft.engine.Block
import com.alientechsoftware.notecraft.engine.Span

/**
 * Changes to a table block, without the editor around them. A table is its head row then its
 * other rows ([Block.head], [Block.rows]); here they are one grid, row 0 being the head. Rows
 * shorter than the widest are padded with empty cells first, so every change sees a full grid.
 */
object TableEdit {
    /** Most rows and columns a change makes, so a held button can't grow a table without end. */
    const val MAX_ROWS = 500
    const val MAX_COLUMNS = 50

    private val EMPTY: List<Span> = emptyList()

    /** A new table of empty cells: [rows] rows (the first is the head) by [columns] columns. */
    fun create(rows: Int = 3, columns: Int = 3): Block {
        val r = rows.coerceIn(1, MAX_ROWS)
        val c = columns.coerceIn(1, MAX_COLUMNS)
        return Block("table", head = List(c) { EMPTY }, rows = List(r - 1) { List(c) { EMPTY } })
    }

    /** The table's rows, the head first, each as wide as the widest. */
    fun grid(table: Block): List<List<List<Span>>> {
        val all = listOf(table.head) + table.rows
        val width = all.maxOfOrNull { it.size }?.coerceAtLeast(1) ?: 1
        return all.map { row -> List(width) { row.getOrNull(it) ?: EMPTY } }
    }

    fun rowCount(table: Block) = 1 + table.rows.size

    fun columnCount(table: Block) = grid(table).first().size

    private fun from(table: Block, grid: List<List<List<Span>>>): Block = table.copy(head = grid.first(), rows = grid.drop(1))

    /** The words in a cell, or null when there is no such cell. */
    fun cell(table: Block, row: Int, column: Int): List<Span>? = grid(table).getOrNull(row)?.getOrNull(column)

    fun setCell(table: Block, row: Int, column: Int, spans: List<Span>): Block {
        val g = grid(table)
        if (row !in g.indices || column !in g[row].indices) return table
        return from(table, g.mapIndexed { r, cells -> if (r == row) cells.mapIndexed { c, old -> if (c == column) spans else old } else cells })
    }

    /** An empty row above or below row [row]. Above the head, the new row becomes the head. */
    fun insertRow(table: Block, row: Int, below: Boolean): Block {
        val g = grid(table)
        if (g.size >= MAX_ROWS) return table
        val at = (row.coerceIn(0, g.lastIndex) + if (below) 1 else 0)
        return from(table, g.toMutableList().apply { add(at, List(g.first().size) { EMPTY }) })
    }

    /** An empty column left or right of column [column]. */
    fun insertColumn(table: Block, column: Int, right: Boolean): Block {
        val g = grid(table)
        if (g.first().size >= MAX_COLUMNS) return table
        val at = column.coerceIn(0, g.first().lastIndex) + if (right) 1 else 0
        return from(table, g.map { cells -> cells.toMutableList().apply { add(at, EMPTY) } })
    }

    /** The table without row [row]; null when it was the last row (the table goes). */
    fun deleteRow(table: Block, row: Int): Block? {
        val g = grid(table)
        if (row !in g.indices) return table
        if (g.size == 1) return null
        return from(table, g.filterIndexed { r, _ -> r != row })
    }

    /** The table without column [column]; null when it was the last column (the table goes). */
    fun deleteColumn(table: Block, column: Int): Block? {
        val g = grid(table)
        if (column !in g.first().indices) return table
        if (g.first().size == 1) return null
        return from(table, g.map { cells -> cells.filterIndexed { c, _ -> c != column } })
    }
}
