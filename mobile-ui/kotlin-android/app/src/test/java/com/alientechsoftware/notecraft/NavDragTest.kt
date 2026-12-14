package com.alientechsoftware.notecraft

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import com.alientechsoftware.notecraft.engine.TreeNode
import com.alientechsoftware.notecraft.ui.NavDrag
import com.alientechsoftware.notecraft.ui.NavDrop
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class NavDragTest {
    private fun node(path: String, kind: String, vararg children: TreeNode) =
        TreeNode(path = path, kind = kind, title = path, color = null, format = null, id = path, readOnly = false, children = children.toList())

    private val a = node("trip/a", "section", node("trip/a/p1", "page"), node("trip/a/p2", "page"))
    private val b = node("trip/b", "section")
    private val c = node("trip/c", "section")
    private val trip = node("trip", "notebook", a, b, c)
    private val home = node("home", "notebook", node("home/x", "section"))
    private val tree = listOf(trip, home)

    private fun find(path: String): TreeNode? = tree.firstNotNullOfOrNull { it.find(path) }

    private val drops = mutableListOf<Pair<String, NavDrop>>()

    /** Notebooks at x 0-100, sections at 100-200, pages at 200-300; rows 50 high. */
    private fun drag(): NavDrag {
        // The app's own lookups, as the view model gives them to the drag.
        val d = NavDrag({ TreeNode.parentOf(tree, it) }, { TreeNode.notebookOf(tree, it) }) { path, to -> drops += path to to }
        tree.forEachIndexed { i, nb -> d.place(nb, Rect(0f, i * 50f, 100f, i * 50f + 50f)) }
        listOf(a, b, c).forEachIndexed { i, s -> d.place(s, Rect(100f, i * 50f, 200f, i * 50f + 50f)) }
        a.children.forEachIndexed { i, p -> d.place(p, Rect(200f, i * 50f, 300f, i * 50f + 50f)) }
        return d
    }

    @Test
    fun aSectionDraggedDownGoesBeforeTheFirstRowBelowTheFinger() {
        val d = drag()
        d.start(a, Offset(150f, 25f))
        d.move(Offset(0f, 60f)) // finger at y 85: over b, above c's middle
        assertEquals(NavDrop("trip", "trip/c", line = "trip/c"), d.target())
        d.move(Offset(0f, 60f)) // y 145: below every row
        assertEquals(NavDrop("trip", "", line = "trip/c", lineBelow = true), d.target())
        d.end()
        assertEquals(listOf("trip/a" to NavDrop("trip", "", line = "trip/c", lineBelow = true)), drops)
    }

    @Test
    fun theTreeLookupsFindParentsAndNotebooks() {
        assertEquals("trip/a", TreeNode.parentOf(tree, "trip/a/p2")?.path)
        assertEquals("trip", TreeNode.parentOf(tree, "trip/b")?.path)
        assertNull("a notebook has no parent", TreeNode.parentOf(tree, "trip"))
        assertEquals("home", TreeNode.notebookOf(tree, "home/x")?.path)
        assertEquals("a notebook is its own", "trip", TreeNode.notebookOf(tree, "trip")?.path)
        assertNull(TreeNode.notebookOf(tree, "elsewhere/x"))
    }

    @Test
    fun stayingWhereItIsDropsNothing() {
        val d = drag()
        d.start(b, Offset(150f, 75f))
        d.move(Offset(0f, 5f))
        assertNull(d.target())
        d.end()
        assertEquals(emptyList<Pair<String, NavDrop>>(), drops)
    }

    @Test
    fun aSectionDroppedOnAnotherNotebookGoesToItsEnd() {
        val d = drag()
        d.start(c, Offset(150f, 125f))
        d.move(Offset(-100f, -50f)) // over "home" at (50, 75)
        assertEquals(NavDrop("home", "", into = "home"), d.target())
        d.move(Offset(0f, -50f)) // over its own notebook: a reorder, not a move
        assertEquals("trip", d.target()?.to)
    }

    @Test
    fun aPageDroppedOnAnotherSectionGoesThere() {
        val d = drag()
        d.start(find("trip/a/p2")!!, Offset(250f, 75f))
        d.move(Offset(-100f, 50f)) // over section c at (150, 125)
        assertEquals(NavDrop("trip/c", "", into = "trip/c"), d.target())
        d.move(Offset(100f, -105f)) // back in the pages column, above p1's middle
        assertEquals(NavDrop("trip/a", "trip/a/p1", line = "trip/a/p1"), d.target())
    }
}
