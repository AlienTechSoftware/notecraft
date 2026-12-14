package com.alientechsoftware.notecraft.ui

import android.view.View
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.contextmenu.data.TextContextMenuItem
import androidx.compose.foundation.text.contextmenu.data.TextContextMenuKeys
import androidx.compose.foundation.text.contextmenu.data.TextContextMenuSession
import androidx.compose.foundation.text.contextmenu.provider.LocalTextContextMenuToolbarProvider
import androidx.compose.foundation.text.contextmenu.provider.TextContextMenuDataProvider
import androidx.compose.foundation.text.contextmenu.provider.TextContextMenuProvider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupPositionProvider
import androidx.compose.ui.window.PopupProperties
import kotlin.coroutines.resume
import kotlinx.coroutines.suspendCancellableCoroutine

/**
 * The menu over selected words on a page: a card of plain words (Cut, Copy, Paste,
 * Select All, whichever the field offers just then) in place of the system's floating bar, as
 * note apps on phones show it. Other items the system adds (translate, look up, smart actions)
 * are left out; the keyboard's own clipboard still has them.
 */
internal class CardTextMenu : TextContextMenuProvider {
    class Shown(val data: TextContextMenuDataProvider, val session: TextContextMenuSession)

    var shown by mutableStateOf<Shown?>(null)
        private set

    // Called by a text field when its menu should show; returns when the menu goes, or is
    // cancelled when the field hides it (the selection went, the field lost focus).
    override suspend fun showTextContextMenu(dataProvider: TextContextMenuDataProvider) {
        suspendCancellableCoroutine { cont ->
            val session = object : TextContextMenuSession {
                override fun close() {
                    if (shown?.session === this) shown = null
                    if (cont.isActive) cont.resume(Unit)
                }
            }
            shown = Shown(dataProvider, session)
            cont.invokeOnCancellation { if (shown?.session === session) shown = null }
        }
    }

    companion object {
        /** The card's items in its order, with the words it shows. */
        val ORDER = listOf(
            TextContextMenuKeys.CutKey to "Cut",
            TextContextMenuKeys.CopyKey to "Copy",
            TextContextMenuKeys.PasteKey to "Paste",
            TextContextMenuKeys.SelectAllKey to "Select All",
        )
    }
}

/**
 * Gives the text fields in [content] the card menu, drawn over them. [suppressed] keeps it away
 * while another bar (a tapped link's) is up.
 */
@Composable
fun PageTextMenu(modifier: Modifier = Modifier, suppressed: Boolean = false, content: @Composable () -> Unit) {
    val menu = remember { CardTextMenu() }
    var host by remember { mutableStateOf<LayoutCoordinates?>(null) }
    CompositionLocalProvider(LocalTextContextMenuToolbarProvider provides menu) {
        Box(modifier.onGloballyPositioned { host = it }) {
            content()
            val shown = menu.shown
            val coords = host
            if (shown != null && coords != null && coords.isAttached && !suppressed) MenuCard(shown, coords)
        }
    }
}

/** Room round the card inside its popup, so the shadow isn't cut off at the popup's edge. */
private val SHADOW_ROOM = 8.dp

/** How far the card keeps from the window's sides. */
private val SIDE_MARGIN = 9.dp

@Composable
private fun MenuCard(shown: CardTextMenu.Shown, host: LayoutCoordinates) {
    val components = shown.data.data().components
    val items = CardTextMenu.ORDER.mapNotNull { (key, label) ->
        components.firstOrNull { it.key == key && it is TextContextMenuItem }?.let { item -> label to { (item as TextContextMenuItem).onClick(shown.session) } }
    }
    if (items.isEmpty()) return
    val bounds = runCatching { shown.data.contentBounds(host) }.getOrNull() ?: return
    MenuBar(Rect(host.localToWindow(bounds.topLeft), host.localToWindow(bounds.bottomRight)), items)
}

/**
 * A row of plain words on a card, just above [selection] (in window pixels), each doing what it
 * says when tapped: the selection card's, and a tapped link's. Wider than the window, it scrolls.
 */
@Composable
internal fun MenuBar(selection: Rect, items: List<Pair<String, () -> Unit>>) {
    val c = LocalChrome.current
    val density = LocalDensity.current
    val view = LocalView.current
    val position = remember(selection, density, view) {
        with(density) { CardPosition(selection, view, gap = 7.dp.roundToPx(), margin = SIDE_MARGIN.roundToPx(), handles = 26.dp.roundToPx(), pad = SHADOW_ROOM.roundToPx()) }
    }
    val shape = RoundedCornerShape(4.dp)
    val widest = LocalConfiguration.current.screenWidthDp.dp - SIDE_MARGIN * 2
    Popup(popupPositionProvider = position, properties = PopupProperties(focusable = false, dismissOnClickOutside = false)) {
        Row(
            Modifier.padding(SHADOW_ROOM).widthIn(max = widest).shadow(5.dp, shape)
                .background(if (c.dark) Color(0xFF404040) else c.menu, shape)
                .horizontalScroll(rememberScrollState())
                .padding(horizontal = 6.dp),
        ) {
            for ((label, onClick) in items) {
                Box(
                    Modifier.height(43.dp).clickable(onClick = onClick).padding(horizontal = 12.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        label,
                        fontSize = 14.sp,
                        fontWeight = FontWeight.Medium,
                        letterSpacing = 0.sp,
                        color = if (c.dark) Color.White else Color.Black,
                        maxLines = 1,
                        softWrap = false,
                    )
                }
            }
        }
    }
}

/**
 * Puts the card just above the selection, centred on it and kept on screen. [bounds] is in
 * window pixels. The popup holds [pad] of room round the card for its shadow, taken off here.
 */
private class CardPosition(val bounds: Rect, val view: View, val gap: Int, val margin: Int, val handles: Int, val pad: Int) : PopupPositionProvider {
    override fun calculatePosition(anchorBounds: IntRect, windowSize: IntSize, layoutDirection: LayoutDirection, popupContentSize: IntSize): IntOffset {
        val card = IntSize(popupContentSize.width - 2 * pad, popupContentSize.height - 2 * pad)
        val at = cardOffset(bounds, visibleFrame(view, windowSize), card, gap, margin, handles)
        return IntOffset(at.x - pad, at.y - pad)
    }
}

/**
 * The part of the window not under the status bar, the navigation bar or the keyboard, in window
 * pixels. The popup is told only the size of it (which shrinks when the keyboard is up), while
 * places are counted from the window's own corner, so the card is kept inside this instead.
 */
private fun visibleFrame(view: View, fallback: IntSize): IntRect {
    val frame = android.graphics.Rect()
    view.getWindowVisibleDisplayFrame(frame)
    if (frame.isEmpty) return IntRect(0, 0, fallback.width, fallback.height)
    val onScreen = IntArray(2).also { view.getLocationOnScreen(it) }
    val inWindow = IntArray(2).also { view.getLocationInWindow(it) }
    val dx = onScreen[0] - inWindow[0]
    val dy = onScreen[1] - inWindow[1]
    return IntRect(frame.left - dx, frame.top - dy, frame.right - dx, frame.bottom - dy)
}

/**
 * Where the card's corner goes, in window pixels: [gap] above the [selection], centred on it and
 * [margin] from the sides of the [visible] part of the window; below it, past the selection
 * [handles], when there is no room above.
 */
internal fun cardOffset(selection: Rect, visible: IntRect, card: IntSize, gap: Int, margin: Int, handles: Int): IntOffset {
    val x = (selection.center.x - card.width / 2f).toInt()
        .coerceAtMost(visible.right - card.width - margin)
        .coerceAtLeast(visible.left + margin)
    val above = selection.top.toInt() - gap - card.height
    val y = if (above >= visible.top + margin) above else selection.bottom.toInt() + handles + gap
    return IntOffset(x, y.coerceIn(visible.top, (visible.bottom - card.height).coerceAtLeast(visible.top)))
}
