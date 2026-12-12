package com.alientechsoftware.notecraft.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.alientechsoftware.notecraft.engine.InkPalette
import com.alientechsoftware.notecraft.engine.Nib
import com.alientechsoftware.notecraft.engine.SpanEdit
import kotlin.math.roundToInt

/** The font a span shows with no family of its own, as the phone draws it. */
const val DEFAULT_FONT = "Roboto"

/** The fonts offered, each drawn in the phone's nearest face (no font files are bundled for them). */
val FONTS = listOf(
    DEFAULT_FONT, "Arial", "Verdana", "Georgia", "Times New Roman", "Noto Serif", "Courier New",
)

val FONT_SIZES = listOf(8, 9, 10, 11, 12, 14, 16, 18, 20, 22, 24, 26, 28, 36, 48, 72)

/** Text colours: names a person knows, as CSS has them. */
val TEXT_COLOURS = listOf(
    "Dark Red" to "#8B0000", "Red" to "#FF0000", "Gold" to "#FFD700", "Yellow" to "#FFFF00", "Lime" to "#00FF00",
    "Dark Green" to "#006400", "Turquoise" to "#40E0D0", "Navy Blue" to "#000080", "Dark Blue" to "#00008B", "Dark Purple" to "#4B0082",
    "Off White" to "#F5F5F5", "Gray" to "#808080", "Black" to "#000000",
)

/** Highlights, also CSS colours. */
val HIGHLIGHTS = listOf(
    "White" to "#FFFFFF", "Black" to "#000000", "Yellow" to "#FFFF00", "Lime" to "#00FF00", "Aqua" to "#00FFFF",
    "Magenta" to "#FF00FF", "Blue" to "#0000FF", "Red" to "#FF0000", "Navy" to "#000080", "Teal" to "#008080",
    "Green" to "#008000", "Purple" to "#800080", "Maroon" to "#800000", "Olive" to "#808000", "Gray" to "#808080",
    "Silver" to "#C0C0C0", "Orange" to "#FFA500", "Pink" to "#FFC0CB", "Light Blue" to "#ADD8E6", "Light Green" to "#90EE90",
)

/** The symbol a tag is drawn as in front of its line, and its colour. */
fun tagLook(id: String): Pair<String, Color> = when (id) {
    "important" -> "★" to Color(0xFFE8A317)
    "question" -> "?" to Color(0xFF7A45B8)
    "remember" -> "✎" to Color(0xFFE07B00)
    "definition" -> "◆" to Color(0xFF1E8A44)
    "highlight" -> "▬" to Color(0xFFE6C200)
    "contact" -> "☺" to Color(0xFF1A5FD0)
    "address" -> "⌂" to Color(0xFF1A5FD0)
    "phone" -> "☎" to Color(0xFF1A5FD0)
    "website" -> "⊕" to Color(0xFF1A5FD0)
    "idea" -> "✦" to Color(0xFFE6C200)
    "critical" -> "!" to Color(0xFFC0392B)
    else -> "•" to Color.Gray
}

fun parseColour(hex: String?): Color? {
    val h = hex?.removePrefix("#") ?: return null
    if (h.length != 6) return null
    return h.toLongOrNull(16)?.let { Color(0xFF000000 or it) }
}

/** The phone's face for a family a page names: serif, monospace, or the usual sans. */
fun familyOf(name: String?): FontFamily? {
    val n = name?.lowercase() ?: return null
    return when {
        listOf("courier", "mono", "consolas", "cascadia", "menlo", "code").any { it in n } -> FontFamily.Monospace
        listOf("times", "georgia", "serif", "cambria", "constantia", "garamond", "caladea", "book", "palatino").any { it in n } && "sans" !in n -> FontFamily.Serif
        listOf("cursive", "script", "comic", "hand").any { it in n } -> FontFamily.Cursive
        else -> null
    }
}

/** HOME: font and size, the marks, colour and highlight, lists, indentation, alignment and styles. */
@Composable
fun HomeRibbon(vm: AppViewModel, ed: PageEditor) {
    val c = LocalChrome.current
    // Read so the fields follow every edit and every move of the caret.
    ed.revision
    ed.selection
    ed.cellSelection
    // The words' look (font, size, marks, colours, alignment) works in a line or a table cell;
    // lists, indents and styles belong to whole lines, so not in a cell.
    val on = (ed.caretIn || ed.cellIn) && ed.editable
    val lines = ed.caretIn && ed.editable
    val span = if (on) ed.spanAtCaret() else null
    val change = { f: (com.alientechsoftware.notecraft.engine.Span) -> com.alientechsoftware.notecraft.engine.Span ->
        ed.setSpan(f)
        vm.edited()
    }
    RibbonRow {
        RibbonField(span?.family ?: DEFAULT_FONT, "Font", on, 100.dp) { close ->
            val current = span?.family ?: DEFAULT_FONT
            for (name in FONTS) {
                MenuRow(selected = name.equals(current, ignoreCase = true), onClick = {
                    change { it.copy(family = if (name == DEFAULT_FONT) null else name) }
                    close()
                }) {
                    Text(name, fontFamily = familyOf(name), fontSize = 17.sp, color = c.navText, modifier = Modifier.widthIn(min = 180.dp))
                }
            }
        }
        RibbonField("${span?.size ?: 11}", "Font size", on, 50.dp, gapAfter = 4.dp) { close ->
            val current = span?.size ?: 11
            for (size in FONT_SIZES) {
                MenuRow(selected = size == current, onClick = {
                    change { it.copy(size = if (size == 11) null else size) }
                    close()
                }) {
                    Text("$size", fontSize = 16.sp, color = c.navText, modifier = Modifier.width(56.dp))
                }
            }
        }
        RibbonDrop(NoteIcons.Bold, "More formatting options", on) { close ->
            for ((mark, icon, label) in listOf(
                Triple(SpanEdit.Mark.Bold, NoteIcons.Bold, "Bold"),
                Triple(SpanEdit.Mark.Italic, NoteIcons.Italic, "Italic"),
                Triple(SpanEdit.Mark.Underline, NoteIcons.Underline, "Underline"),
                Triple(SpanEdit.Mark.Strike, NoteIcons.Strike, "Strikethrough"),
            )) {
                BigGlyph(icon, label, active = ed.markActive(mark)) {
                    ed.toggleMark(mark)
                    vm.edited()
                    close()
                }
            }
        }
        RibbonDrop(NoteIcons.FontColor, "Font Color", on, dots = false, under = { ColourBar(parseColour(span?.colour)) }) { close ->
            SwatchGrid(TEXT_COLOURS, selected = span?.colour, lighten = c.dark) { hex ->
                change { it.copy(colour = hex) }
                close()
            }
            MenuText("Automatic") {
                change { it.copy(colour = null) }
                close()
            }
        }
        RibbonDrop(NoteIcons.Highlighter, "Highlight", on, dots = false, under = { ColourBar(parseColour(span?.highlight)) }) { close ->
            SwatchGrid(HIGHLIGHTS, selected = span?.highlight, lighten = false) { hex ->
                change { it.copy(highlight = hex) }
                close()
            }
            WideButton("No Color") {
                change { it.copy(highlight = null) }
                close()
            }
        }
        RibbonDrop(NoteIcons.Bullets, "Lists", lines) { close ->
            BigGlyph(NoteIcons.Bullets, "Bullets", active = false) { ed.toggleList(ordered = false, task = false); vm.edited(); close() }
            BigGlyph(NoteIcons.Numbers, "Numbering", active = false) { ed.toggleList(ordered = true, task = false); vm.edited(); close() }
        }
        RibbonDrop(NoteIcons.Indent, "Indentation", lines) { close ->
            BigGlyph(NoteIcons.Outdent, "Decrease Indent", active = false) { ed.indent(-1); vm.edited(); close() }
            BigGlyph(NoteIcons.Indent, "Increase Indent", active = false) { ed.indent(1); vm.edited(); close() }
        }
        val align = if (on) ed.alignOfFocused() else "left"
        RibbonDrop(alignIcon(align), "Alignment", on) { close ->
            for ((id, label) in listOf("left" to "Align Left", "center" to "Align Center", "right" to "Align Right")) {
                BigGlyph(alignIcon(id), label, active = id == align) { ed.setAlign(id); vm.edited(); close() }
            }
        }
        RibbonDrop(NoteIcons.Styles, "Styles", lines, dots = false) { close ->
            val current = ed.blockStyleOfFocused()
            // A short list that scrolls, opened at the line's own style, so it fits under the
            // ribbon even with the keyboard up.
            val shown = remember { BringIntoViewRequester() }
            Column(Modifier.heightIn(max = 250.dp).verticalScroll(rememberScrollState())) {
                for ((id, label) in STYLES) {
                    Box(
                        Modifier.padding(horizontal = 8.dp, vertical = 3.dp).widthIn(min = 240.dp)
                            .then(if (id == current) Modifier.bringIntoViewRequester(shown).border(1.dp, c.muted) else Modifier)
                            .clickable(role = Role.Button) { ed.setBlockStyle(id); vm.edited(); close() }
                            .padding(horizontal = 12.dp, vertical = 8.dp),
                    ) {
                        StyleSample(id, label)
                    }
                }
            }
            LaunchedEffect(current) { shown.bringIntoView() }
        }
    }
}

private val STYLES = listOf(
    "h1" to "Heading 1", "h2" to "Heading 2", "h3" to "Heading 3", "h4" to "Heading 4", "h5" to "Heading 5", "h6" to "Heading 6",
    "quote" to "Quote", "code" to "Code", "normal" to "Normal",
)

@Composable
private fun StyleSample(id: String, label: String) {
    val c = LocalChrome.current
    val s = headingLook(id, c)
    Text(label, fontSize = s.size.sp, fontWeight = s.weight, fontStyle = s.style, fontFamily = s.family, color = s.colour ?: c.navText, maxLines = 1)
}

/** How a style looks, shared by the page and the Styles menu. */
data class Look(val size: Float, val weight: FontWeight?, val style: FontStyle?, val family: FontFamily?, val colour: Color?)

fun headingLook(id: String, c: Chrome): Look {
    val pt = 16f / 11f
    return when (id) {
        "h1" -> Look(16 * pt, FontWeight.Light, null, null, c.accent)
        "h2" -> Look(13.5f * pt, FontWeight.Light, null, null, c.accent)
        "h3" -> Look(12 * pt, FontWeight.Bold, null, null, c.accent)
        "h4" -> Look(12 * pt, FontWeight.Bold, FontStyle.Italic, null, c.accent)
        "h5" -> Look(11 * pt, FontWeight.Bold, null, null, null)
        "h6" -> Look(11 * pt, null, FontStyle.Italic, null, c.accent)
        "quote" -> Look(11 * pt, null, FontStyle.Italic, null, c.muted)
        "code" -> Look(10 * pt, null, null, FontFamily.Monospace, null)
        else -> Look(11 * pt, null, null, null, null)
    }
}

private fun alignIcon(id: String) = when (id) {
    "center" -> NoteIcons.AlignCenter
    "right" -> NoteIcons.AlignRight
    else -> NoteIcons.AlignLeft
}

@Composable
private fun ColourBar(colour: Color?) {
    val c = LocalChrome.current
    Box(
        Modifier.padding(top = 1.dp).width(18.dp).height(4.dp)
            .then(if (colour != null) Modifier.background(colour) else Modifier.border(1.dp, c.ribbonIcon)),
    )
}

/** A menu row whose content is drawn by the caller (a font in its face, a size). */
@Composable
private fun MenuRow(selected: Boolean, onClick: () -> Unit, content: @Composable () -> Unit) {
    val c = LocalChrome.current
    Box(
        Modifier.fillMaxWidth().background(if (selected) c.menuSelected else Color.Transparent)
            .clickable(role = Role.Button, onClick = onClick).padding(horizontal = 16.dp, vertical = 10.dp),
    ) { content() }
}

/** A big glyph button in a narrow menu: the marks, the lists, indentation, alignment. */
@Composable
private fun BigGlyph(icon: ImageVector, label: String, active: Boolean, onClick: () -> Unit) {
    val c = LocalChrome.current
    Box(
        Modifier.size(width = 72.dp, height = 52.dp).background(if (active) c.menuSelected else Color.Transparent)
            .clickable(role = Role.Button, onClickLabel = label, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, contentDescription = label, tint = c.navText, modifier = Modifier.size(28.dp))
    }
}

/** Round swatches, five to a row. [lighten] shows dark colours light on a dark menu, as they read there. */
@Composable
private fun SwatchGrid(colours: List<Pair<String, String>>, selected: String?, lighten: Boolean, onPick: (String) -> Unit) {
    val c = LocalChrome.current
    Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        for (row in colours.chunked(5)) {
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                for ((name, hex) in row) {
                    val base = parseColour(hex) ?: Color.Gray
                    val shown = if (lighten) readableOnDark(base) else base
                    val on = hex.equals(selected, ignoreCase = true)
                    Box(
                        Modifier.size(36.dp).then(if (on) Modifier.border(2.dp, c.navText, CircleShape) else Modifier).padding(if (on) 4.dp else 0.dp)
                            .background(shown, CircleShape).border(1.dp, c.divider, CircleShape)
                            .clickable(role = Role.Button, onClickLabel = name) { onPick(hex) },
                    )
                }
            }
        }
    }
}

private fun Color.luminance(): Float = 0.2126f * red + 0.7152f * green + 0.0722f * blue

/** A text colour as it is shown on a dark page: a dark one is lightened, so it still reads. */
fun readableOnDark(colour: Color): Color =
    if (colour.luminance() < 0.2f) androidx.compose.ui.graphics.lerp(colour, Color.White, 0.85f) else colour

@Composable
private fun WideButton(label: String, onClick: () -> Unit) {
    val c = LocalChrome.current
    Box(
        Modifier.padding(horizontal = 12.dp, vertical = 4.dp).fillMaxWidth().height(40.dp).border(1.dp, c.muted)
            .clickable(role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Text(label, color = c.navText, fontSize = 15.sp)
    }
}

/** INSERT: pictures, files, a to-do, tags and links. */
@Composable
fun InsertRibbon(vm: AppViewModel, ed: PageEditor, recording: Boolean, onPicture: () -> Unit, onAudio: () -> Unit, onFile: () -> Unit, onLink: () -> Unit) {
    ed.revision
    val on = ed.caretIn && ed.editable
    // The first command sits nearer the edge than HOME's font field does.
    RibbonRow(start = 0.dp) {
        RibbonButton(NoteIcons.Camera, "Pictures", enabled = ed.editable, width = 53.dp, onClick = onPicture)
        RibbonButton(NoteIcons.Mic, "Audio", enabled = ed.editable, active = recording, width = 53.dp, onClick = onAudio)
        RibbonButton(NoteIcons.Attach, "File", enabled = ed.editable, width = 53.dp, onClick = onFile)
        RibbonButton(NoteIcons.Task, "To Do", enabled = on, width = 53.dp) { ed.toggleList(ordered = false, task = true); vm.edited() }
        Box(Modifier.width(53.dp), contentAlignment = Alignment.Center) {
            RibbonDrop(NoteIcons.Tag, "Tags", on, dots = false) { close ->
                MenuTag("◯", LocalChrome.current.accent, "To Do") { ed.toggleList(ordered = false, task = true); vm.edited(); close() }
                for ((id, label) in PageEditor.TAGS) {
                    val (symbol, colour) = tagLook(id)
                    MenuTag(symbol, colour, label) { ed.toggleTag(id); vm.edited(); close() }
                }
            }
        }
        RibbonButton(NoteIcons.Link, "Link", enabled = on, width = 53.dp, onClick = onLink)
        TableControl(vm, ed) { insert -> RibbonButton(NoteIcons.Table, "Table", enabled = ed.editable, width = 53.dp, onClick = insert) }
    }
}

/**
 * Table: in a table cell, the table's menu; elsewhere, a button ([button]) that puts a new
 * 3 x 3 table after the caret's line.
 */
@Composable
fun TableControl(vm: AppViewModel, ed: PageEditor, button: @Composable (insert: () -> Unit) -> Unit) {
    val inCell = ed.editable && ed.tableCell?.let { (i, _, _) -> ed.blocks.getOrNull(i)?.kind == "table" } == true
    if (inCell) {
        Box(Modifier.width(53.dp), contentAlignment = Alignment.Center) {
            RibbonDrop(NoteIcons.Table, "Table", enabled = true, dots = false) { close -> TableMenu(vm, ed, close) }
        }
    } else {
        button { ed.insertTable(); vm.edited() }
    }
}

/**
 * The table's menu: add a row or column beside the caret's cell, or take one (or all) away; hide
 * or show the table's borders; give the caret's cell a colour (Cell Color opens the colours in
 * the menu's place).
 */
@Composable
fun TableMenu(vm: AppViewModel, ed: PageEditor, close: () -> Unit) {
    val c = LocalChrome.current
    var colours by remember { mutableStateOf(false) }
    val cell = ed.tableCell
    val table = cell?.let { ed.blocks.getOrNull(it.first) }
    if (colours && cell != null) {
        val current = table?.look?.cell(cell.second, cell.third)?.shade
        Column(Modifier.padding(horizontal = 12.dp, vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            for (row in NoteColors.names.chunked(5)) {
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    for (name in row) {
                        val on = name == current
                        Box(
                            Modifier.size(36.dp).clip(CircleShape)
                                .border(if (on) 3.dp else 1.dp, if (on) c.accent else c.divider, CircleShape)
                                .padding(if (on) 5.dp else 1.dp)
                                .background(NoteColors.cellShade(name, c.dark, c.page).let { androidx.compose.ui.graphics.lerp(it, NoteColors.of(name, 0, c.dark), 0.35f) }, CircleShape)
                                .clickable(role = Role.RadioButton, onClickLabel = name) {
                                    close()
                                    ed.setCellShade(name)
                                    vm.edited()
                                }
                                .semantics { contentDescription = name.replaceFirstChar { it.uppercase() }; selected = on },
                        )
                    }
                }
            }
            MenuRow(selected = false, onClick = {
                close()
                ed.setCellShade(null)
                vm.edited()
            }) {
                Text("No Color", fontSize = 16.sp, color = c.navText, modifier = Modifier.widthIn(min = 180.dp))
            }
        }
        return
    }
    val hidden = table?.look?.borderless == true
    val items = listOf(
        "above" to "Insert Above",
        "below" to "Insert Below",
        "left" to "Insert Left",
        "right" to "Insert Right",
        "deleteRow" to "Delete Row",
        "deleteColumn" to "Delete Column",
        "deleteTable" to "Delete Table",
    )
    for ((id, label) in items) {
        MenuRow(selected = false, onClick = {
            close()
            ed.tableCommand(id)
            vm.edited()
        }) {
            Text(label, fontSize = 16.sp, color = c.navText, modifier = Modifier.widthIn(min = 180.dp))
        }
    }
    MenuRow(selected = false, onClick = {
        close()
        ed.setBordersHidden(!hidden)
        vm.edited()
    }) {
        Text(if (hidden) "Show Border" else "Hide Border", fontSize = 16.sp, color = c.navText, modifier = Modifier.widthIn(min = 180.dp))
    }
    MenuRow(selected = false, onClick = { colours = true }) {
        Text("Cell Color", fontSize = 16.sp, color = c.navText, modifier = Modifier.widthIn(min = 180.dp))
    }
}

@Composable
private fun MenuTag(symbol: String, colour: Color, label: String, onClick: () -> Unit) {
    val c = LocalChrome.current
    Row(
        Modifier.widthIn(min = 230.dp).clickable(role = Role.Button, onClick = onClick).padding(horizontal = 16.dp, vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.width(28.dp), contentAlignment = Alignment.Center) { Text(symbol, color = colour, fontSize = 18.sp, fontWeight = FontWeight.Bold) }
        Spacer(Modifier.width(12.dp))
        Text(label, color = c.navText, fontSize = 16.sp)
    }
}

/**
 * DRAW: four pens, two highlighters, the stroke eraser and the lasso, each seen nib first with
 * a band of its ink, the picked one underlined. A picked tool draws on the page until Stop (or
 * another tab) puts it down; the picked pen tapped again opens its colours and widths. What the
 * lasso chooses is deleted from a card over it on the page, so this row never changes length.
 * The ink is the page's `ink.svg`, as on the desktop.
 */
@Composable
fun DrawRibbon(ed: PageEditor, tool: Int?, onNib: (Int, Nib) -> Unit, onTool: (Int?) -> Unit) {
    val c = LocalChrome.current
    val layer = ed.ink
    val on = layer?.canDraw == true
    var penMenu by remember { mutableStateOf<Int?>(null) }
    RibbonRow(start = 16.dp) {
        InkLayer.RACK.forEachIndexed { i, nib ->
            Box {
                DrawTool(
                    if (nib.isHighlighter) NoteIcons.MarkerTip else NoteIcons.PenTip,
                    if (nib.isHighlighter) NoteIcons.MarkerBand else NoteIcons.PenBand,
                    inkColour(nib.colour, c.dark, highlighter = false),
                    nib.label,
                    enabled = on,
                    picked = tool == i,
                ) { if (tool == i) penMenu = i else onTool(i) }
                // Drawing has no keyboard to keep, so this one takes the keys: Back or a tap
                // outside it (the pen's own button included) closes it.
                AppMenu(penMenu == i, onDismiss = { penMenu = null }) {
                    PenMenu(nib) { onNib(i, it) }
                }
            }
        }
        DrawTool(NoteIcons.Eraser, null, Color.Unspecified, "Stroke Eraser", enabled = on, picked = tool == ERASER) { onTool(if (tool == ERASER) null else ERASER) }
        DrawTool(NoteIcons.Select, null, Color.Unspecified, "Shape select", enabled = false, picked = false) {}
        DrawTool(NoteIcons.Lasso, null, Color.Unspecified, "Lasso select", enabled = on, picked = tool == LASSO) { onTool(if (tool == LASSO) null else LASSO) }
        val stop = if (tool != null) c.ribbonIcon else c.ribbonDisabled
        Row(
            Modifier.fillMaxHeight().clickable(enabled = tool != null, role = Role.Button, onClickLabel = "Stop drawing") { onTool(null) }
                .padding(start = 18.dp, end = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(NoteIcons.StopInk, contentDescription = null, tint = stop, modifier = Modifier.size(24.dp))
            Spacer(Modifier.width(10.dp))
            Text("Stop", color = stop, fontSize = 15.sp)
        }
        if (layer != null && !layer.complete) {
            Text("This page's drawing could not be read in full, so it is not changed here.", color = c.muted, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/**
 * One of DRAW's tools: its [icon] in the ribbon's colour with its [band] over it in [ink], and
 * a short accent line under it while it is the one picked.
 */
@Composable
private fun DrawTool(icon: ImageVector, band: ImageVector?, ink: Color, label: String, enabled: Boolean, picked: Boolean, onClick: () -> Unit) {
    val c = LocalChrome.current
    Box(
        Modifier.width(44.dp).fillMaxHeight()
            .clickable(enabled = enabled, role = Role.Button, onClickLabel = label, onClick = onClick)
            .semantics { contentDescription = label; selected = picked },
        contentAlignment = Alignment.Center,
    ) {
        Box(Modifier.size(26.dp)) {
            Icon(icon, contentDescription = null, tint = if (enabled) c.ribbonIcon else c.ribbonDisabled, modifier = Modifier.matchParentSize())
            if (band != null) Icon(band, contentDescription = null, tint = if (enabled) ink else ink.copy(alpha = 0.45f), modifier = Modifier.matchParentSize())
        }
        if (picked) Box(Modifier.align(Alignment.BottomCenter).width(28.dp).height(2.dp).background(c.accent))
    }
}

/**
 * A pen's colours and width: a sample stroke as the pen draws now, its kind's colours six to a
 * row as they read on the page (the one in use ringed), and a slider over its nine widths.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun PenMenu(nib: Nib, onPick: (Nib) -> Unit) {
    val c = LocalChrome.current
    val highlighter = nib.isHighlighter
    val widths = InkPalette.widths(nib.tool)
    Column(Modifier.width(282.dp).padding(horizontal = 11.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        val sample = inkColour(nib.colour, c.dark, highlighter)
        Canvas(Modifier.fillMaxWidth().height(44.dp)) {
            // A gentle wave, as a pen is tried on paper.
            val w = size.width * 0.66f
            val x = (size.width - w) / 2f
            val y = size.height / 2f
            val wave = Path().apply {
                moveTo(x, y + 6.dp.toPx())
                cubicTo(x + w * 0.22f, y - 9.dp.toPx(), x + w * 0.42f, y - 6.dp.toPx(), x + w * 0.62f, y + 4.dp.toPx())
                cubicTo(x + w * 0.8f, y + 11.dp.toPx(), x + w * 0.93f, y + 7.dp.toPx(), x + w, y - 1.dp.toPx())
            }
            val thick = (nib.width * density).coerceIn(1f, 16.dp.toPx())
            drawPath(wave, sample, style = Stroke(width = thick, cap = if (highlighter) StrokeCap.Butt else StrokeCap.Round, join = StrokeJoin.Round))
        }
        for (row in InkPalette.colours(nib.tool).chunked(6)) {
            Row(Modifier.fillMaxWidth()) {
                for ((name, hex) in row) {
                    val on = hex.equals(nib.colour, ignoreCase = true)
                    Box(
                        Modifier.size(43.dp)
                            .clickable(role = Role.RadioButton, onClickLabel = name) { onPick(nib.with(colour = hex)) }
                            .semantics { contentDescription = name; selected = on },
                        contentAlignment = Alignment.Center,
                    ) {
                        // The ring sits just outside the swatch, a hair apart from it.
                        if (on) Box(Modifier.size(32.dp).border(1.5.dp, c.navText, CircleShape))
                        Box(Modifier.size(27.dp).background(inkColour(hex, c.dark, highlighter = false), CircleShape).border(1.dp, c.divider, CircleShape))
                    }
                }
            }
        }
        val step = widths.indexOfFirst { it == nib.width }.coerceAtLeast(0)
        // A thin line filled in the accent up to a round knob.
        Slider(
            value = step.toFloat(),
            onValueChange = { v -> widths.getOrNull(v.roundToInt())?.let { if (it != nib.width) onPick(nib.with(width = it)) } },
            valueRange = 0f..(widths.size - 1).toFloat(),
            steps = (widths.size - 2).coerceAtLeast(0),
            thumb = { Box(Modifier.size(16.dp).background(c.accent, CircleShape)) },
            track = { state ->
                Canvas(Modifier.fillMaxWidth().height(16.dp)) {
                    val span = state.valueRange.endInclusive - state.valueRange.start
                    val f = if (span > 0f) ((state.value - state.valueRange.start) / span).coerceIn(0f, 1f) else 0f
                    val y = size.height / 2f
                    val line = 2.dp.toPx()
                    drawLine(c.divider, Offset(0f, y), Offset(size.width, y), line, StrokeCap.Round)
                    drawLine(c.accent, Offset(0f, y), Offset(size.width * f, y), line, StrokeCap.Round)
                }
            },
            modifier = Modifier.padding(horizontal = 14.dp, vertical = 10.dp).semantics { contentDescription = "Stroke width" },
        )
    }
}

/** VIEW: the paper, the page's colour, and back to 100%. */
@Composable
fun ViewRibbon(vm: AppViewModel, ed: PageEditor, zoom: Float, onZoom: (Float) -> Unit) {
    val c = LocalChrome.current
    RibbonRow {
        RibbonDrop(NoteIcons.Paper, "Paper", enabled = true, withLabel = true) { close ->
            // A plain list: the page itself shows which paper it is on.
            Column(Modifier.widthIn(min = 223.dp)) {
                MenuText("Rule lines") { vm.setLook(paper = "college"); close() }
                MenuText("Grid lines") { vm.setLook(paper = "grid-medium"); close() }
                MenuText("Hide lines") { vm.setLook(paper = "none"); close() }
            }
        }
        Spacer(Modifier.width(15.dp))
        RibbonDrop(NoteIcons.PageColor, "Page color", enabled = true, withLabel = true) { close ->
            // Round swatches of the page tints, as they would show behind the page.
            Column(Modifier.padding(horizontal = 8.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                for (row in NoteColors.names.chunked(3)) {
                    Row(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                        for (name in row) {
                            val on = ed.pageColor == name
                            val tint = NoteColors.pageTint(name, c.dark, c.page).let { if (c.dark) it else androidx.compose.ui.graphics.lerp(it, NoteColors.of(name, 0, false), 0.25f) }
                            Box(
                                Modifier.size(27.dp).background(tint, CircleShape)
                                    .border(if (on) 2.dp else 1.dp, if (on) c.navText else c.muted.copy(alpha = 0.5f), CircleShape)
                                    .clickable(role = Role.Button, onClickLabel = name) { vm.setLook(color = name); close() },
                            )
                        }
                    }
                }
            }
            WideButton("No Color") { vm.setLook(color = "none"); close() }
        }
        Spacer(Modifier.width(19.dp))
        RibbonTextButton(NoteIcons.Zoom, "Zoom to 100%", enabled = zoom != 1f) { onZoom(1f) }
    }
}
