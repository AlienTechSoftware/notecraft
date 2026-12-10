package com.alientechsoftware.notecraft.ui

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.unit.dp

/**
 * The app's icons, drawn here as simple strokes on a 24-unit grid (original shapes, no icon
 * font or image assets). Tinted by the Icon that shows them.
 */
object NoteIcons {
    private fun stroked(name: String, vararg paths: String): ImageVector {
        val b = ImageVector.Builder(name = name, defaultWidth = 24.dp, defaultHeight = 24.dp, viewportWidth = 24f, viewportHeight = 24f)
        for (d in paths) {
            b.addPath(
                pathData = PathParser().parsePathString(d).toNodes(),
                stroke = SolidColor(Color.Black),
                // Thin lines, as phone ribbons draw them.
                strokeLineWidth = 1.6f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            )
        }
        return b.build()
    }

    private fun filled(name: String, vararg paths: String): ImageVector {
        val b = ImageVector.Builder(name = name, defaultWidth = 24.dp, defaultHeight = 24.dp, viewportWidth = 24f, viewportHeight = 24f)
        for (d in paths) b.addPath(pathData = PathParser().parsePathString(d).toNodes(), fill = SolidColor(Color.Black))
        return b.build()
    }

    val Back by lazy { stroked("back", "M15 5L8 12L15 19") }
    val Forward by lazy { stroked("forward", "M9 5L16 12L9 19") }
    val Up by lazy { stroked("up", "M5 15L12 8L19 15") }
    val Down by lazy { stroked("down", "M5 9L12 16L19 9") }

    /** The arrow that leaves Settings and Search. */
    val Arrow by lazy { stroked("arrow", "M19.5 12H4.5", "M11 5.5L4.5 12L11 18.5") }
    val Plus by lazy { stroked("plus", "M12 5V19", "M5 12H19") }
    val Search by lazy { stroked("search", "M10.5 4a6.5 6.5 0 1 0 0 13a6.5 6.5 0 1 0 0-13", "M15.5 15.5L20 20") }
    val More by lazy {
        filled(
            "more",
            "M12 4.5a1.75 1.75 0 1 0 0 3.5a1.75 1.75 0 1 0 0-3.5",
            "M12 10.25a1.75 1.75 0 1 0 0 3.5a1.75 1.75 0 1 0 0-3.5",
            "M12 16a1.75 1.75 0 1 0 0 3.5a1.75 1.75 0 1 0 0-3.5",
        )
    }
    val Close by lazy { stroked("close", "M6 6L18 18", "M18 6L6 18") }
    val Notebook by lazy { stroked("notebook", "M6 3H17a2 2 0 0 1 2 2V19a2 2 0 0 1-2 2H6Z", "M9 3V21", "M3.5 7H6", "M3.5 12H6", "M3.5 17H6") }
    val Folder by lazy { stroked("folder", "M3 7a2 2 0 0 1 2-2H9l2 2H19a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z") }
    val Page by lazy { stroked("page", "M7 3H14L18 7V20a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1Z", "M14 3V7H18", "M9 12H15", "M9 16H15") }
    val Bullets by lazy { stroked("bullets", "M9 6H20", "M9 12H20", "M9 18H20", "M4.5 6h0.01", "M4.5 12h0.01", "M4.5 18h0.01") }
    val Numbers by lazy { stroked("numbers", "M10 6H20", "M10 12H20", "M10 18H20", "M4 5L5.5 4V8", "M4 10.5a1.5 1.5 0 0 1 3 0c0 1.5-3 2-3 3.5H7", "M4 16.5H6.5L5 18a1.5 1.5 0 1 1-1 2.5") }
    val Task by lazy { stroked("task", "M5 4H19a1 1 0 0 1 1 1V19a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1Z", "M8 12L11 15L16 9") }
    val Indent by lazy { stroked("indent", "M11 6H20", "M11 12H20", "M11 18H20", "M4 9L7 12L4 15") }
    val Outdent by lazy { stroked("outdent", "M11 6H20", "M11 12H20", "M11 18H20", "M7 9L4 12L7 15") }
    val Undo by lazy { stroked("undo", "M9 14L4 9L9 4", "M4 9H14a6 6 0 0 1 0 12H11") }
    val Redo by lazy { stroked("redo", "M15 14L20 9L15 4", "M20 9H10a6 6 0 0 0 0 12H13") }
    val Keyboard by lazy { stroked("keyboard", "M3 6H21V18H3Z", "M7 10h0.01", "M11 10h0.01", "M15 10h0.01", "M7 14H17") }
    val Check by lazy { stroked("check", "M5 12L10 17L19 7") }
    val Menu by lazy { stroked("menu", "M4 6H20", "M4 12H20", "M4 18H20") }
    val Bold by lazy { stroked("bold", "M7 4H13a4 4 0 0 1 0 8H7Z", "M7 12H14a4 4 0 0 1 0 8H7Z") }
    val Italic by lazy { stroked("italic", "M10 4H18", "M6 20H14", "M14 4L10 20") }
    val Underline by lazy { stroked("underline", "M7 4V11a5 5 0 0 0 10 0V4", "M5 21H19") }
    val Strike by lazy { stroked("strike", "M5 12H19", "M16 7a4 3 0 0 0-4-2c-2.5 0-4 1.3-4 3", "M8 17a4 3 0 0 0 4 2c2.5 0 4-1.3 4-3") }
    val FontColor by lazy { stroked("font colour", "M7 16L12 3L17 16", "M9 11.5H15") }
    val Highlighter by lazy { stroked("highlighter", "M8 3H16V9L14 12V16H10V12L8 9Z", "M9 7H15") }
    val AlignLeft by lazy { stroked("align left", "M4 6H20", "M4 10H14", "M4 14H20", "M4 18H14") }
    val AlignCenter by lazy { stroked("align center", "M4 6H20", "M7 10H17", "M4 14H20", "M7 18H17") }
    val AlignRight by lazy { stroked("align right", "M4 6H20", "M10 10H20", "M4 14H20", "M10 18H20") }
    val Styles by lazy { stroked("styles", "M3 17L8 5L13 17", "M5 13H11", "M13 21L21 11L19 9L11 19Z") }
    val Camera by lazy { stroked("camera", "M4 8H8L10 5H14L16 8H20V19H4Z", "M12 10a3.5 3.5 0 1 0 0 7a3.5 3.5 0 1 0 0-7") }
    val CopyMove by lazy { stroked("copy or move", "M12 21H5V3H13L17 7V11", "M13 3V7H17", "M13 17H21", "M18 14L21 17L18 20") }
    val RenameBox by lazy { stroked("rename", "M9 7H4V17H9", "M15 7H20V17H15", "M12 4V20", "M10 4H14", "M10 20H14") }
    /** Voice (dictation): a microphone with the sound going out of it. */
    val Dictate by lazy { stroked("dictate", "M9 3a3 3 0 0 0-3 3V11a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3", "M3 10a6 6 0 0 0 12 0", "M9 16V20", "M17 8a4 4 0 0 1 0 6", "M19.5 5.5a7.5 7.5 0 0 1 0 11") }
    val Mic by lazy { stroked("microphone", "M12 3a3 3 0 0 0-3 3V12a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3", "M6 11a6 6 0 0 0 12 0", "M12 17V21") }
    val Attach by lazy { stroked("attach", "M16 7V16a4 4 0 0 1-8 0V6a2.5 2.5 0 0 1 5 0V15a1 1 0 0 1-2 0V8") }
    val Tag by lazy { stroked("tag", "M3 12V4H11L20 13L13 20Z", "M7.5 7.5h0.01") }
    val Link by lazy { stroked("link", "M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1", "M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1") }
    val Table by lazy { stroked("table", "M4 5H20V19H4Z", "M4 9.7H20", "M4 14.3H20", "M9.3 5V19", "M14.7 5V19") }
    val Pen by lazy { stroked("pen", "M4 20L5 15L16 4L20 8L9 19Z", "M14 6L18 10") }

    // The drawing tools, seen nib first: the outline in the ribbon's colour, and over it the band
    // and point in the tool's ink.
    val PenTip by lazy { stroked("pen tip", "M5 8H19L14 17H10Z", "M10 17L12 20.5L14 17") }
    val PenBand by lazy { filled("pen band", "M5 4H19V7H5Z", "M11 18.5H13L12 20.5Z") }
    val MarkerTip by lazy { stroked("marker tip", "M6 8H18V11L15 14V19L9 21V14L6 11Z") }
    val MarkerBand by lazy { filled("marker band", "M6 4H18V7H6Z", "M9.8 15H14.2V18.4L9.8 19.9Z") }

    /** Stop drawing: a pen's nib with a crossed circle by it. */
    val StopInk by lazy { stroked("stop drawing", "M10 8H21L17 16H14Z", "M14 16L15.5 19.5L17 16", "M6.5 3a3.5 3.5 0 1 0 0 7a3.5 3.5 0 1 0 0-7", "M5.1 5.1L7.9 7.9", "M7.9 5.1L5.1 7.9") }
    val Eraser by lazy { stroked("eraser", "M4 16L13 7L19 13L13 19H8Z", "M11 19H20") }
    val Lasso by lazy { stroked("lasso", "M12 4C7 4 4 6.5 4 9.5S7 15 12 15S20 12.5 20 9.5S17 4 12 4", "M7 14C6 16 7 19 9 20") }
    val Select by lazy { stroked("select", "M6 3L6 18L10 14L13 20L15.5 19L12.5 13H18Z") }
    val Paper by lazy { stroked("paper", "M5 3H19V21H5Z", "M8 8H16", "M8 12H16", "M8 16H16") }
    val PageColor by lazy { stroked("page colour", "M5 11L11 5L18 12L12 18Z", "M19 15c0 1.5 1 2.5 1 3.5a1 1 0 0 1-2 0c0-1 1-2 1-3.5", "M4 21H20") }
    val Zoom by lazy { stroked("zoom", "M10.5 4a6.5 6.5 0 1 0 0 13a6.5 6.5 0 1 0 0-13", "M15.5 15.5L20 20", "M8 10.5H13") }
    val Settings by lazy { stroked("settings", "M12 9a3 3 0 1 0 0 6a3 3 0 1 0 0-6", "M12 2V5", "M12 19V22", "M2 12H5", "M19 12H22", "M4.9 4.9L7 7", "M17 17L19.1 19.1", "M4.9 19.1L7 17", "M17 7L19.1 4.9") }
    val Clock by lazy { stroked("recent", "M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18", "M12 7V12L15 14") }
    val Book by lazy { stroked("book", "M3 5H9a3 3 0 0 1 3 3V20a2 2 0 0 0-2-2H3Z", "M21 5H15a3 3 0 0 0-3 3V20a2 2 0 0 1 2-2H21Z") }
    val Trash by lazy { stroked("delete", "M4 7H20", "M9 7V4H15V7", "M6 7L7 20H17L18 7") }
    val Rename by lazy { stroked("rename", "M4 20L5 15L16 4L20 8L9 19Z", "M14 6L18 10") }
    val Caret by lazy { filled("open", "M7 10H17L12 15Z") }
}
