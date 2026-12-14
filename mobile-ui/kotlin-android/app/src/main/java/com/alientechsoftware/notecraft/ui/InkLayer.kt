package com.alientechsoftware.notecraft.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import com.alientechsoftware.notecraft.engine.InkPage
import com.alientechsoftware.notecraft.engine.InkStroke
import com.alientechsoftware.notecraft.engine.Nib

/** The ink file in a page's folder, as the desktop names it. */
const val INK_FILE = "ink.svg"

/**
 * The ink on an open page: its strokes in page points, what the file held when it was last read
 * or written (for the save's check), and undo for the DRAW tab. Changes bump [revision]; the view
 * model saves a moment after the last one.
 */
class InkLayer(page: InkPage, val editable: Boolean) {
    val strokes = mutableStateListOf<InkStroke>().apply { addAll(page.strokes) }

    /** False when the file held lines that could not be read back: drawing would lose them. */
    val complete = page.complete
    val canDraw get() = editable && complete

    var savedText: String? = page.text
    var revision by mutableIntStateOf(0)
        private set
    var savedRevision = 0
    val dirty get() = revision != savedRevision

    /**
     * The stroke being drawn now, in page points (x, y and pressure in turn), painted as a plain
     * line until its finished stroke is added. Grown in place; [liveRevision] says when to repaint.
     */
    var live: ArrayList<Float>? = null
        private set
    var liveRevision by mutableIntStateOf(0)
        private set

    fun startLive(): ArrayList<Float> = ArrayList<Float>(768).also { live = it; liveRevision++ }
    fun liveMoved() { liveRevision++ }
    fun endLive(which: Any?) {
        if (which == null || live === which) { live = null; liveRevision++ }
    }

    private val undo = ArrayDeque<List<InkStroke>>()
    private val redo = ArrayDeque<List<InkStroke>>()
    fun canUndo() = undo.isNotEmpty()
    fun canRedo() = redo.isNotEmpty()

    private fun change(edit: () -> Unit) {
        remember(strokes.toList())
        edit()
        revision++
        // Any other change during a rub (a stroke the pen finished just then) is its own step;
        // what the rub takes after it is another.
        rubStep = false
    }

    private fun remember(before: List<InkStroke>) {
        undo.addLast(before)
        if (undo.size > 40) undo.removeFirst()
        redo.clear()
    }

    /**
     * One rub of the eraser is one step to undo, remembered at its first hit with the strokes as
     * they are then; a rub that takes nothing leaves no step.
     */
    private var rubbing = false
    private var rubStep = false
    fun startRub() { rubbing = true; rubStep = false }
    fun endRub() { rubbing = false; rubStep = false }

    fun add(stroke: InkStroke) = change { strokes.add(stroke) }

    // ---- lasso select ----

    /** The strokes a lasso has chosen, to move or delete together. */
    var chosen by mutableStateOf<List<InkStroke>>(emptyList())
        private set

    /** The lasso being drawn now: x, y pairs in page points; [loopRevision] says when to repaint. */
    var loop: ArrayList<Float>? = null
        private set
    var loopRevision by mutableIntStateOf(0)
        private set

    /** How far the chosen strokes are being dragged, before they are let go. */
    var dragging by mutableStateOf(Offset.Zero)
        private set

    fun startLoop(): ArrayList<Float> = ArrayList<Float>(256).also { loop = it; chosen = emptyList(); loopRevision++ }
    fun loopMoved() { loopRevision++ }

    /** The lasso is closed: the strokes mostly inside it are chosen. */
    fun endLoop() {
        val points = loop ?: return
        loop = null
        loopRevision++
        val ring = points.toFloatArray()
        chosen = strokes.filter { it.within(ring) }
    }

    fun clearChosen() {
        chosen = emptyList()
        dragging = Offset.Zero
    }

    /** The box round the chosen strokes (their readings and half their width), or null. */
    fun chosenBounds(): Rect? {
        var l = Float.MAX_VALUE; var t = Float.MAX_VALUE; var r = -Float.MAX_VALUE; var b = -Float.MAX_VALUE
        for (s in chosen) {
            val half = s.width / 2f
            var i = 0
            while (i + 1 < s.dabs.size) {
                l = minOf(l, s.dabs[i] - half); r = maxOf(r, s.dabs[i] + half)
                t = minOf(t, s.dabs[i + 1] - half); b = maxOf(b, s.dabs[i + 1] + half)
                i += 3
            }
        }
        return if (l <= r && t <= b) Rect(l, t, r, b) else null
    }

    fun dragBy(by: Offset) { dragging += by }

    /** A drag let go of without moving anything (it turned into a pinch). */
    fun cancelDrag() { dragging = Offset.Zero }

    /** The chosen strokes let go where they were dragged: one step to undo. */
    fun dropChosen() {
        val by = dragging
        dragging = Offset.Zero
        if (chosen.isEmpty() || (kotlin.math.abs(by.x) < 0.5f && kotlin.math.abs(by.y) < 0.5f)) return
        val moved = chosen.map { it.movedBy(by.x, by.y) }
        val old = chosen.toSet()
        change {
            val kept = strokes.map { s -> if (s in old) moved[chosen.indexOf(s)] else s }
            strokes.clear(); strokes.addAll(kept)
        }
        chosen = moved
    }

    /** Delete on a lasso's choice: the chosen strokes go, as one step to undo. */
    fun deleteChosen(): Boolean {
        if (chosen.isEmpty()) return false
        val gone = chosen.toSet()
        change { strokes.removeAll(gone) }
        clearChosen()
        return true
    }

    /** The stroke eraser: takes away every stroke within [radius] of the point. True when one went. */
    fun eraseAt(x: Float, y: Float, radius: Float): Boolean = eraseAlong(x, y, x, y, radius)

    /** The stroke eraser moved from ([x0], [y0]) to ([x1], [y1]): every stroke it passed within [radius] of goes. */
    fun eraseAlong(x0: Float, y0: Float, x1: Float, y1: Float, radius: Float): Boolean {
        val hit = strokes.filter { it.touches(x0, y0, x1, y1, radius) }
        if (hit.isEmpty()) return false
        if (!rubbing) {
            change { strokes.removeAll(hit.toSet()) }
        } else {
            if (!rubStep) {
                remember(strokes.toList())
                rubStep = true
            }
            strokes.removeAll(hit.toSet())
            revision++
        }
        return true
    }

    fun undo() {
        clearChosen()
        rubStep = false
        val before = undo.removeLastOrNull() ?: return
        redo.addLast(strokes.toList())
        strokes.clear(); strokes.addAll(before)
        revision++
    }

    fun redo() {
        clearChosen()
        rubStep = false
        val after = redo.removeLastOrNull() ?: return
        undo.addLast(strokes.toList())
        strokes.clear(); strokes.addAll(after)
        revision++
    }

    companion object {
        /** The pens a new rack starts with, as a phone's note app racks them: four pens, two highlighters. */
        val FIRST_RACK = listOf(
            Nib("pen", "#202020", 3f, "Black pen"),
            Nib("pen", "#d02121", 3f, "Red pen"),
            Nib("pen", "#1a2e78", 3f, "Dark blue pen"),
            Nib("pen", "#167f3d", 3f, "Green pen"),
            Nib("highlighter", "#ffdd33", 14f, "Yellow highlighter"),
            Nib("highlighter", "#6fe39a", 14f, "Light green highlighter"),
        )

        /**
         * The pens on the DRAW tab as they are now: each can be given another colour and width
         * (tap the picked pen again). Kept by the app ([AppViewModel.setNib]).
         */
        val RACK = mutableStateListOf<Nib>().apply { addAll(FIRST_RACK) }

        /** The rack as kept: the six pens, or the first rack where a kept one isn't a pen of the same kind. */
        fun rackFrom(json: String?): List<Nib> {
            val kept = runCatching { org.json.JSONArray(json ?: return FIRST_RACK) }.getOrNull() ?: return FIRST_RACK
            return FIRST_RACK.mapIndexed { i, first -> Nib.parse(kept.optJSONObject(i))?.takeIf { it.tool == first.tool } ?: first }
        }

        fun rackJson(rack: List<Nib>): String = org.json.JSONArray(rack.map { it.toJson() }).toString()
    }
}
