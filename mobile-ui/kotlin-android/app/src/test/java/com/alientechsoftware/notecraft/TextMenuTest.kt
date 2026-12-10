package com.alientechsoftware.notecraft

import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import com.alientechsoftware.notecraft.ui.CardTextMenu
import com.alientechsoftware.notecraft.ui.cardOffset
import org.junit.Assert.assertEquals
import org.junit.Test

class TextMenuTest {
    private val window = IntRect(0, 0, 1080, 2340)
    private val card = IntSize(400, 88)

    private fun at(selection: Rect, visible: IntRect = window) = cardOffset(selection, visible, card, gap = 14, margin = 18, handles = 53)

    @Test
    fun theCardSitsAboveTheSelectionCentredOnIt() {
        assertEquals(IntOffset(340, 1000 - 14 - 88), at(Rect(500f, 1000f, 580f, 1040f)))
    }

    @Test
    fun theCardStaysOnScreenAtEitherSide() {
        assertEquals(18, at(Rect(100f, 1000f, 160f, 1040f)).x)
        assertEquals(1080 - 400 - 18, at(Rect(990f, 1000f, 1060f, 1040f)).x)
    }

    @Test
    fun withNoRoomAboveTheCardGoesBelowTheHandles() {
        assertEquals(90 + 53 + 14, at(Rect(500f, 50f, 580f, 90f)).y)
    }

    @Test
    fun withTheKeyboardUpTheCardStillSitsJustAboveTheSelection() {
        // The visible part of the window then runs from under the status bar to the keyboard's top.
        val visible = IntRect(0, 85, 1080, 1401)
        assertEquals(1357 - 14 - 88, at(Rect(197f, 1357f, 360f, 1401f), visible).y)
        assertEquals("a selection scrolled out of sight keeps the card in view", 85, at(Rect(500f, -200f, 580f, -160f), visible).y)
    }

    @Test
    fun theCardListsTheFourCommandsInOrder() {
        assertEquals(listOf("Cut", "Copy", "Paste", "Select All"), CardTextMenu.ORDER.map { it.second })
    }
}
