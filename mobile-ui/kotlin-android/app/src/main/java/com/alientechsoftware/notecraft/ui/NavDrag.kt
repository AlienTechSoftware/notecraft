package com.alientechsoftware.notecraft.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import com.alientechsoftware.notecraft.engine.TreeNode

/**
 * Where a dragged row would go: into [to], just before [before] ("" for last). [line] is the
 * row the drop line is drawn over (its top edge, or its bottom edge when [lineBelow]); [into]
 * is the row lit up when the drag would move it into that notebook or section.
 */
data class NavDrop(val to: String, val before: String, val line: String? = null, val lineBelow: Boolean = false, val into: String? = null)

/**
 * A section, section group or page dragged in the notebook columns, as phone note apps let one
 * be: held (a long press) and moved with the finger. Dropped among its own kind it takes
 * that place; a section dropped on another notebook goes to the end of it, a page dropped on
 * another section to the end of that. Notebooks aren't dragged.
 */
class NavDrag(private val parentOf: (String) -> TreeNode?, private val notebookOf: (String) -> TreeNode?, private val onDrop: (String, NavDrop) -> Unit) {
    /** The row being dragged, or null. */
    var held by mutableStateOf<TreeNode?>(null)
        private set

    /** How far the dragged row has gone up or down since it was taken hold of. */
    var dy by mutableFloatStateOf(0f)
        private set

    /** Where it would go if let go now, or null for nowhere new. */
    var drop by mutableStateOf<NavDrop?>(null)
        private set

    private var finger = Offset.Zero

    /** Every row shown that a drag can go to, with its box in window pixels. */
    private val rows = mutableMapOf<String, Pair<TreeNode, Rect>>()

    fun place(node: TreeNode, box: Rect) {
        rows[node.path] = node to box
    }

    fun forget(path: String) {
        rows.remove(path)
    }

    fun start(node: TreeNode, at: Offset) {
        held = node
        dy = 0f
        finger = at
        drop = null
    }

    fun move(by: Offset) {
        if (held == null) return
        dy += by.y
        finger += by
        drop = target()
    }

    fun end() {
        val node = held
        val to = drop
        cancel()
        if (node != null && to != null) onDrop(node.path, to)
    }

    fun cancel() {
        held = null
        dy = 0f
        drop = null
    }

    /** Sections and section groups trade places with each other; pages with pages. */
    private fun sameKind(a: TreeNode, b: TreeNode) = if (b.isPage) a.isPage else a.isSection || a.isGroup

    internal fun target(): NavDrop? {
        val node = held ?: return null
        val parent = parentOf(node.path) ?: return null
        val own = rows[node.path]?.second ?: return null
        val over = rows.values.firstOrNull { (n, box) -> n.path != node.path && box.contains(finger) }?.first
        if (over != null) {
            if (node.isPage && over.isSection && over.path != parent.path) return NavDrop(over.path, "", into = over.path)
            if ((node.isSection || node.isGroup) && over.isNotebook && notebookOf(node.path)?.path != over.path) return NavDrop(over.path, "", into = over.path)
        }
        // Among its own kind in its own column: before the first one lower than the finger.
        val siblings = rows.values
            .filter { (n, box) -> n.path != node.path && box.center.x in own.left..own.right && parentOf(n.path)?.path == parent.path && sameKind(n, node) }
            .sortedBy { it.second.top }
        val all = parent.children.filter { sameKind(it, node) }
        val next = siblings.firstOrNull { it.second.center.y > finger.y }?.first
        // Below the last row shown: before the one after it, if the list goes on out of sight.
        val before = next?.path ?: siblings.lastOrNull()?.first?.let { last ->
            all.drop(all.indexOfFirst { it.path == last.path } + 1).firstOrNull { it.path != node.path }?.path
        } ?: ""
        val now = all.getOrNull(all.indexOfFirst { it.path == node.path } + 1)?.path ?: ""
        if (before == now) return null
        return if (next != null) NavDrop(parent.path, before, line = next.path) else NavDrop(parent.path, before, line = siblings.lastOrNull()?.first?.path, lineBelow = true)
    }
}

/** The drag in progress in the notebook columns, for their rows. */
val LocalNavDrag = staticCompositionLocalOf<NavDrag?> { null }
