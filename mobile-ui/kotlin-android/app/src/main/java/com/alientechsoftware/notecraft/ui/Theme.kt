package com.alientechsoftware.notecraft.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp

/**
 * NoteCraft's own colours: the Default theme of the desktop app (crates/ui-egui/src/theme.rs,
 * its purple accent) and the section colours of notecraft_model::NodeColor, light and dark.
 */
object NoteColors {
    val accentLight = Color(0xFF7A45B8)
    val accentDark = Color(0xFFB085E8)

    private val sectionLight = mapOf(
        "purple" to Color(0xFF7A45B8), "blue" to Color(0xFF1A5FD0), "teal" to Color(0xFF0F828C),
        "green" to Color(0xFF1E8A44), "yellow" to Color(0xFFA87400), "orange" to Color(0xFFC25A11),
        "red" to Color(0xFFC0392B), "magenta" to Color(0xFFA8277A), "gray" to Color(0xFF5B6472),
    )
    private val sectionDark = mapOf(
        "purple" to Color(0xFFB085E8), "blue" to Color(0xFF8FB8FF), "teal" to Color(0xFF5ACFD8),
        "green" to Color(0xFF6CD08A), "yellow" to Color(0xFFF2C94C), "orange" to Color(0xFFFFA862),
        "red" to Color(0xFFFF8A80), "magenta" to Color(0xFFF08ACE), "gray" to Color(0xFFB4BCC8),
    )

    /** The colours a notebook, a section or a page can be given, in the desktop's order. */
    val names = listOf("purple", "blue", "teal", "green", "yellow", "orange", "red", "magenta", "gray")

    /** A node's colour; one without a colour of its own takes one from its place in the list. */
    fun of(name: String?, index: Int, dark: Boolean): Color {
        val table = if (dark) sectionDark else sectionLight
        return table[name] ?: table.getValue(names[Math.floorMod(index, names.size)])
    }

    /** A table cell shaded [name]: a stronger wash than a page's, so it stands out on one. */
    fun cellShade(name: String?, dark: Boolean, base: Color): Color {
        val c = (if (dark) sectionDark else sectionLight)[name] ?: return base
        return lerp(base, c, if (dark) 0.32f else 0.26f)
    }

    /** A page's background in [name]: a light wash of the colour (a deep one in the dark). */
    fun pageTint(name: String?, dark: Boolean, base: Color): Color {
        val c = (if (dark) sectionDark else sectionLight)[name] ?: return base
        return lerp(base, c, if (dark) 0.16f else 0.12f)
    }
}

/**
 * The colours of the app's frame, laid out as phone note-taking apps usually are: a coloured
 * bar with the ribbon's tabs under it, columns of notebooks, sections and pages, and the page.
 */
@Immutable
data class Chrome(
    val dark: Boolean,
    val statusBar: Color,
    val bar: Color,
    val onBar: Color,
    val onBarDim: Color,
    val tabSelected: Color,
    val onTabSelected: Color,
    val ribbon: Color,
    val ribbonIcon: Color,
    val ribbonDisabled: Color,
    val ribbonPressed: Color,
    val menu: Color,
    val menuSelected: Color,
    val page: Color,
    val pageText: Color,
    val dateText: Color,
    val rule: Color,
    val notebooks: Color,
    val column: Color,
    val selected: Color,
    val divider: Color,
    val navText: Color,
    val muted: Color,
    val accent: Color,
    val boxBar: Color,
    val paperLine: Color,
    val field: Color,
)

val LightChrome = Chrome(
    dark = false,
    statusBar = Color(0xFF49296E),
    bar = NoteColors.accentLight,
    onBar = Color.White,
    onBarDim = Color(0x99FFFFFF),
    tabSelected = Color.White,
    onTabSelected = Color(0xFF262626),
    ribbon = Color.White,
    ribbonIcon = Color(0xFF444444),
    ribbonDisabled = Color(0xFFBDBDBD),
    ribbonPressed = Color(0xFFE6E6E6),
    menu = Color.White,
    menuSelected = Color(0xFFE6E6E6),
    page = Color.White,
    pageText = Color.Black,
    dateText = Color(0xFF767676),
    rule = Color(0xFF8A8886),
    notebooks = Color(0xFFF1F1F1),
    column = Color.White,
    selected = Color(0xFFCACACA),
    divider = Color(0xFFE1E1E1),
    navText = Color(0xFF343434),
    muted = Color(0xFF6E6E6E),
    accent = NoteColors.accentLight,
    boxBar = Color(0xFFE1E1E1),
    paperLine = Color(0xFFD5DCE6),
    field = Color(0xFFE1E1E1),
)

val DarkChrome = Chrome(
    dark = true,
    statusBar = Color(0xFF212121),
    bar = Color(0xFF212121),
    onBar = Color.White,
    onBarDim = Color(0x80FFFFFF),
    tabSelected = Color.Black,
    onTabSelected = Color.White,
    ribbon = Color.Black,
    ribbonIcon = Color(0xFFE6E6E6),
    ribbonDisabled = Color(0xFF5A5A5A),
    ribbonPressed = Color(0xFF292929),
    menu = Color.Black,
    menuSelected = Color(0xFF292929),
    page = Color(0xFF201F1E),
    pageText = Color(0xFFEDEBE9),
    dateText = Color(0xFFA19F9D),
    rule = Color(0xFF797775),
    notebooks = Color.Black,
    column = Color.Black,
    selected = Color(0xFF292929),
    divider = Color(0xFF292929),
    navText = Color(0xFFE1E1E1),
    muted = Color(0xFF919191),
    accent = NoteColors.accentDark,
    boxBar = Color(0xFF3B3A39),
    paperLine = Color(0xFF3A3A3A),
    field = Color(0xFF3B3A39),
)

val LocalChrome = staticCompositionLocalOf { LightChrome }

private val Light = lightColorScheme(
    primary = NoteColors.accentLight,
    onPrimary = Color.White,
    primaryContainer = Color(0xFFEDE4F7),
    onPrimaryContainer = Color(0xFF2B1648),
    secondary = Color(0xFF5F5875),
    background = Color.White,
    onBackground = Color(0xFF1E1A2B),
    surface = Color.White,
    onSurface = Color(0xFF1E1A2B),
    surfaceVariant = Color(0xFFEEEEF3),
    onSurfaceVariant = Color(0xFF5F5875),
    surfaceContainer = Color.White,
    surfaceContainerHigh = Color.White,
    outline = Color(0xFFCAC6D6),
    outlineVariant = Color(0xFFE2E0E9),
    error = Color(0xFFB3261E),
)

private val Dark = darkColorScheme(
    primary = NoteColors.accentDark,
    onPrimary = Color(0xFF2B1648),
    primaryContainer = Color(0xFF4A2F70),
    onPrimaryContainer = Color(0xFFEDE4F7),
    secondary = Color(0xFFA59DBB),
    background = Color.Black,
    onBackground = Color(0xFFECE8F5),
    surface = Color(0xFF1B1B1B),
    onSurface = Color(0xFFECE8F5),
    surfaceVariant = Color(0xFF26232F),
    onSurfaceVariant = Color(0xFFA59DBB),
    surfaceContainer = Color(0xFF1B1B1B),
    surfaceContainerHigh = Color(0xFF242424),
    outline = Color(0xFF4A4558),
    outlineVariant = Color(0xFF34303F),
    error = Color(0xFFFF8A80),
)

@Composable
fun NoteCraftTheme(dark: Boolean = isSystemInDarkTheme(), content: @Composable () -> Unit) {
    CompositionLocalProvider(LocalChrome provides if (dark) DarkChrome else LightChrome) {
        MaterialTheme(colorScheme = if (dark) Dark else Light, content = content)
    }
}
