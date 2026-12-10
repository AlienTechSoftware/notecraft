package com.alientechsoftware.notecraft

import com.alientechsoftware.notecraft.engine.Block
import com.alientechsoftware.notecraft.engine.Span
import com.alientechsoftware.notecraft.ui.TableEdit
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Test

class TableEditTest {
    private fun cells(t: Block) = TableEdit.grid(t).map { row -> row.map { cell -> cell.joinToString("") { it.text } } }

    private fun table(vararg rows: List<String>): Block =
        Block("table", head = rows.first().map { listOf(Span(it)) }, rows = rows.drop(1).map { r -> r.map { listOf(Span(it)) } })

    @Test
    fun aNewTableIsThreeByThreeAndEmpty() {
        val t = TableEdit.create()
        assertEquals("table", t.kind)
        assertEquals(3, TableEdit.rowCount(t))
        assertEquals(3, TableEdit.columnCount(t))
        assertEquals(List(3) { List(3) { "" } }, cells(t))
    }

    @Test
    fun shortRowsArePaddedToTheWidest() {
        val t = Block("table", head = listOf(listOf(Span("a")), listOf(Span("b"))), rows = listOf(listOf(listOf(Span("c")))))
        assertEquals(listOf(listOf("a", "b"), listOf("c", "")), cells(t))
    }

    @Test
    fun aCellIsSetInPlace() {
        val t = TableEdit.setCell(table(listOf("a", "b"), listOf("c", "d")), 1, 0, listOf(Span("x", bold = true)))
        assertEquals(listOf(listOf("a", "b"), listOf("x", "d")), cells(t))
        assertEquals(true, TableEdit.cell(t, 1, 0)?.single()?.bold)
        // a cell that isn't there changes nothing
        val same = table(listOf("a"))
        assertSame(same, TableEdit.setCell(same, 5, 5, listOf(Span("x"))))
    }

    @Test
    fun rowsGoInAboveAndBelow() {
        val t = table(listOf("h1", "h2"), listOf("a", "b"))
        assertEquals(listOf(listOf("h1", "h2"), listOf("", ""), listOf("a", "b")), cells(TableEdit.insertRow(t, 0, below = true)))
        assertEquals(listOf(listOf("h1", "h2"), listOf("a", "b"), listOf("", "")), cells(TableEdit.insertRow(t, 1, below = true)))
        // above the head: the new row is the head now
        val above = TableEdit.insertRow(t, 0, below = false)
        assertEquals(listOf("", ""), above.head.map { c -> c.joinToString("") { it.text } })
        assertEquals(3, TableEdit.rowCount(above))
    }

    @Test
    fun columnsGoInLeftAndRight() {
        val t = table(listOf("h1", "h2"), listOf("a", "b"))
        assertEquals(listOf(listOf("", "h1", "h2"), listOf("", "a", "b")), cells(TableEdit.insertColumn(t, 0, right = false)))
        assertEquals(listOf(listOf("h1", "", "h2"), listOf("a", "", "b")), cells(TableEdit.insertColumn(t, 0, right = true)))
    }

    @Test
    fun deletingTheLastRowOrColumnTakesTheTable() {
        val t = table(listOf("h1", "h2"), listOf("a", "b"))
        assertEquals(listOf(listOf("a", "b")), cells(TableEdit.deleteRow(t, 0)!!))
        assertEquals(listOf(listOf("h2"), listOf("b")), cells(TableEdit.deleteColumn(t, 0)!!))
        assertNull(TableEdit.deleteRow(table(listOf("only", "row")), 0))
        assertNull(TableEdit.deleteColumn(table(listOf("x"), listOf("y")), 0))
        // out of range: unchanged
        assertSame(t, TableEdit.deleteRow(t, 9))
    }

    @Test
    fun aTableStopsGrowingAtItsLimits() {
        val wide = TableEdit.create(1, TableEdit.MAX_COLUMNS)
        assertSame(wide, TableEdit.insertColumn(wide, 0, right = true))
        val tall = TableEdit.create(TableEdit.MAX_ROWS, 1)
        assertSame(tall, TableEdit.insertRow(tall, 0, below = true))
        assertEquals(1, TableEdit.rowCount(TableEdit.create(-4, -4)))
    }
}
