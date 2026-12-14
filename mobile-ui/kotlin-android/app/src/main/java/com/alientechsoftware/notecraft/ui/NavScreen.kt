package com.alientechsoftware.notecraft.ui

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitLongPressOrCancellation
import androidx.compose.foundation.gestures.drag as followDrag
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import com.alientechsoftware.notecraft.engine.TreeNode

/** What the columns' dialogs ask about. */
sealed interface NavDialog {
    data object NewNotebook : NavDialog
    data object NewSection : NavDialog
    data object NewGroup : NavDialog
    data object MoreNotebooks : NavDialog
    data class Rename(val node: TreeNode) : NavDialog
    data class Colour(val node: TreeNode) : NavDialog
    data class Delete(val node: TreeNode) : NavDialog
    data class CopyMove(val node: TreeNode) : NavDialog
}

private val ROW_HEIGHT = 48.dp

/**
 * The home screen: notebooks, the open notebook's sections and the open section's pages, side
 * by side over the whole height, with a slice of the page at the right edge.
 */
@Composable
fun NavScreen(vm: AppViewModel) {
    val drag = remember(vm) { NavDrag(vm::parentOf, vm::notebookOf) { path, to -> vm.place(path, to.to, to.before) } }
    CompositionLocalProvider(LocalNavDrag provides drag) { NavColumns(vm) }
}

@Composable
private fun NavColumns(vm: AppViewModel) {
    val c = LocalChrome.current
    var dialog by remember { mutableStateOf<NavDialog?>(null) }
    val held = vm.selection
    if (isNarrow()) {
        NarrowNav(vm, held) { dialog = it }
        NavDialogs(vm, dialog) { dialog = null }
        return
    }
    Column(Modifier.fillMaxSize().background(c.column)) {
        if (held != null) {
            ActionBar(vm, held) { dialog = it }
        } else {
            TopBar("NoteCraft") {
                BarIcon(NoteIcons.Search, "Search") { vm.open(Screen.Search) }
                BarMenu(
                    listOf(
                        "New section group" to { dialog = NavDialog.NewGroup },
                        "Refresh" to { vm.refresh() },
                        "Settings" to { vm.open(Screen.Settings) },
                    ),
                    // A section group goes in the open notebook: with none open there is nowhere to put it.
                    enabled = { it != "New section group" || vm.navNotebook != null },
                )
            }
        }
        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
            val notebooksWidth = maxWidth * 0.313f
            val sectionsWidth = maxWidth * 0.313f
            val pagesWidth = maxWidth * 0.303f
            Row(Modifier.fillMaxSize()) {
                NotebooksColumn(vm, Modifier.width(notebooksWidth).fillMaxHeight().dimmed(held != null && !held.isNotebook)) { dialog = it }
                VLine()
                if (vm.navNotebook == null) {
                    RecentColumn(vm, Modifier.width(sectionsWidth + pagesWidth + 1.dp).fillMaxHeight().dimmed(held != null && !held.isPage))
                } else {
                    Column(Modifier.width(sectionsWidth + pagesWidth + 1.dp).fillMaxHeight()) {
                        Banner(vm.navNotebook?.let(vm::node)?.title.orEmpty())
                        Row(Modifier.weight(1f)) {
                            SectionsColumn(vm, Modifier.width(sectionsWidth).fillMaxHeight().dimmed(held != null && (held.isNotebook || held.isPage))) { dialog = it }
                            VLine()
                            PagesColumn(vm, Modifier.width(pagesWidth).fillMaxHeight().dimmed(held != null && !held.isPage))
                        }
                    }
                }
                VLine()
                Peek(vm, Modifier.weight(1f).fillMaxHeight())
            }
        }
    }
    NavDialogs(vm, dialog) { dialog = null }
}

/** The bar while a row is held: close, then what can be done to that notebook, section or page. */
@Composable
private fun ActionBar(vm: AppViewModel, node: TreeNode, onDialog: (NavDialog) -> Unit) {
    val context = LocalContext.current
    val kind = when {
        node.isNotebook -> "notebook"
        node.isGroup -> "section group"
        node.isSection -> "section"
        else -> "page"
    }
    // The bar names nothing: the held row is marked in its column.
    TopBar("", navIcon = NoteIcons.Close, navLabel = "Done", onNav = { vm.selection = null }) {
        if (!node.isNotebook) BarIcon(NoteIcons.Trash, "Delete $kind") { onDialog(NavDialog.Delete(node)) }
        if (node.isPage) BarIcon(NoteIcons.CopyMove, "Copy or move page") { onDialog(NavDialog.CopyMove(node)) }
        if (!node.isPage) BarIcon(NoteIcons.RenameBox, "Rename $kind") { onDialog(NavDialog.Rename(node)) }
        val more = buildList<Pair<String, () -> Unit>> {
            if (node.isPage) add("Rename page" to { onDialog(NavDialog.Rename(node)) })
            if (!node.isPage) add("Colour" to { onDialog(NavDialog.Colour(node)) })
            if (!node.isNotebook) {
                add("Move up" to { vm.moveUp(node.path, true) })
                add("Move down" to { vm.moveUp(node.path, false) })
            }
            if (node.isPage) {
                add("Make subpage" to { vm.demote(node.path, true) })
                add("Promote subpage" to { vm.demote(node.path, false) })
            }
            if (node.isNotebook) add("Close notebook" to { vm.delete(node) })
            if (node.isSection && node.path != vm.defaultSection) add("Set as default" to { vm.setDefault(node) })
            if (node.isPage || node.isSection) {
                add("Add to Home screen" to {
                    vm.selection = null
                    if (!pinToHome(context, node)) vm.message = "This home screen does not take shortcuts."
                })
            }
        }
        BarMenu(more)
    }
}

@Composable
private fun VLine() {
    Box(Modifier.width(1.dp).fillMaxHeight().background(LocalChrome.current.divider))
}

@Composable
private fun HLine() {
    Box(Modifier.fillMaxWidth().height(1.dp).background(LocalChrome.current.divider))
}

/** The open notebook's name over its sections and pages. */
@Composable
private fun Banner(title: String) {
    val c = LocalChrome.current
    Column {
        Box(Modifier.fillMaxWidth().height(ROW_HEIGHT).padding(horizontal = 17.dp), contentAlignment = Alignment.CenterStart) {
            Text(title, color = c.navText, fontSize = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        HLine()
    }
}

/** A row in a column: tap opens it, holding it picks it for the bar's actions. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun NavRow(
    selected: Boolean,
    held: Boolean,
    selectedColor: Color? = null,
    height: Dp = ROW_HEIGHT,
    rest: Color = Color.Transparent,
    // The notebook, section or page the row shows, when a drag may drop on it; [dragged] when
    // the row itself can be held and dragged (sections, section groups, pages).
    dragNode: TreeNode? = null,
    dragged: Boolean = false,
    onClick: () -> Unit,
    onLongClick: (() -> Unit)?,
    content: @Composable RowScope.() -> Unit,
) {
    val c = LocalChrome.current
    val drag = LocalNavDrag.current.takeIf { dragNode != null }
    var box by remember { mutableStateOf(androidx.compose.ui.geometry.Rect.Zero) }
    val moving = drag != null && drag.held?.path == dragNode?.path
    val drop = drag?.drop
    val lit = drop != null && drop.into == dragNode?.path
    if (drag != null && dragNode != null) DisposableEffect(dragNode.path) { onDispose { drag.forget(dragNode.path) } }
    val bg = when {
        held || lit -> c.menuSelected
        selected -> selectedColor ?: c.selected
        else -> rest
    }
    val holdable = drag != null && dragNode != null && dragged
    val hold by rememberUpdatedState(onLongClick)
    val haptics = LocalHapticFeedback.current
    Row(
        Modifier.fillMaxWidth().height(height)
            .then(
                if (drag != null && dragNode != null) {
                    Modifier.onGloballyPositioned { co -> box = co.boundsInWindow().also { drag.place(dragNode, it) } }
                } else {
                    Modifier
                },
            )
            // A row that can be dragged takes its long press below, with the drag.
            .combinedClickable(role = Role.Button, onClick = onClick, onLongClick = if (holdable) null else onLongClick)
            .then(
                if (drag != null && dragNode != null && dragged) {
                    // One gesture, seen before the click: held, the row is chosen (as a long press
                    // chooses any row); moved while still held, it is dragged. The lift is used up
                    // here, so a held row isn't opened as well. This sits outside the moving layer
                    // below, so the finger is measured against the row's place, not its picture.
                    Modifier.pointerInput(dragNode.path) {
                        awaitEachGesture {
                            val down = awaitFirstDown(requireUnconsumed = false)
                            val long = awaitLongPressOrCancellation(down.id) ?: return@awaitEachGesture
                            haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                            hold?.invoke()
                            drag.start(dragNode, box.topLeft + long.position)
                            try {
                                long.consume()
                                val lifted = followDrag(long.id) { change ->
                                    drag.move(change.positionChange())
                                    change.consume()
                                }
                                currentEvent.changes.forEach { it.consume() }
                                if (lifted) drag.end()
                            } finally {
                                // Not let go here (cancelled, or the row went while held): the drag
                                // ends with nothing moved, unless another row's drag has begun since.
                                if (drag.held?.path == dragNode.path) drag.cancel()
                            }
                        }
                    }
                } else {
                    Modifier
                },
            )
            .then(if (moving) Modifier.zIndex(1f).graphicsLayer { translationY = drag.dy; shadowElevation = 6.dp.toPx() } else Modifier)
            .background(bg)
            .drawWithContent {
                drawContent()
                // Where the dragged row would land: a line over the row it would go before.
                if (drop != null && drop.line == dragNode?.path) {
                    val y = if (drop.lineBelow) size.height - 1.dp.toPx() else 1.dp.toPx()
                    drawLine(c.accent, androidx.compose.ui.geometry.Offset(0f, y), androidx.compose.ui.geometry.Offset(size.width, y), 2.dp.toPx())
                }
            },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (held) {
            Box(Modifier.padding(start = 6.dp).size(14.dp).border(2.dp, c.accent, CircleShape).padding(3.dp).background(c.accent, CircleShape))
        }
        content()
    }
}

@Composable
private fun RowText(text: String, bold: Boolean, modifier: Modifier = Modifier, size: Int = 16) {
    Text(
        text,
        color = LocalChrome.current.navText,
        fontSize = size.sp,
        fontWeight = if (bold) FontWeight.Bold else null,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
        modifier = modifier,
    )
}

/** "+ Notebook", "+ Section", "+ Page" at the foot of a column. */
@Composable
private fun AddButton(label: String, enabled: Boolean = true, onClick: () -> Unit) {
    val c = LocalChrome.current
    // A narrow phone's bar is slimmer: 48 dp, the label at 52 in 15 sp.
    val narrow = isNarrow()
    Column {
        HLine()
        Row(
            Modifier.fillMaxWidth().height(if (narrow) 48.dp else 55.dp).clickable(enabled = enabled, role = Role.Button, onClick = onClick)
                .padding(start = if (narrow) 17.dp else 16.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(NoteIcons.Plus, contentDescription = null, tint = if (enabled) c.accent else c.muted, modifier = Modifier.size(24.dp))
            Spacer(Modifier.width(if (narrow) 11.dp else 16.dp))
            Text(label, color = if (enabled) c.accent else c.muted, fontSize = if (narrow) 15.sp else 18.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

@Composable
private fun NotebooksColumn(vm: AppViewModel, modifier: Modifier, narrow: Boolean = false, onDialog: (NavDialog) -> Unit) {
    val c = LocalChrome.current
    // A narrow phone lists them alone, as a white block of shorter rows a little below the bar;
    // with no column beside it, no row is marked as the open one.
    val height = if (narrow) 44.dp else ROW_HEIGHT
    val rest = if (narrow) c.column else Color.Transparent
    Column(modifier.background(c.notebooks)) {
        LazyColumn(Modifier.weight(1f)) {
            if (narrow) item { Spacer(Modifier.height(24.dp)) }
            item {
                val on = !narrow && vm.navNotebook == null
                NavRow(selected = on, held = false, height = height, rest = rest, onClick = vm::showRecent, onLongClick = null) {
                    NavIcon(NoteIcons.Clock, c.accent)
                    RowText("Recent Pages", bold = on, modifier = Modifier.padding(end = 8.dp))
                }
            }
            itemsIndexed(vm.tree, key = { _, n -> n.path }) { i, nb ->
                val on = !narrow && vm.navNotebook == nb.path
                NavRow(on, held = vm.selection?.path == nb.path, height = height, rest = rest, dragNode = nb, onClick = { vm.selectNotebook(nb.path) }, onLongClick = { vm.selection = nb }) {
                    NavIcon(NoteIcons.Book, NoteColors.of(nb.color, i, c.dark))
                    RowText(nb.title, bold = on, modifier = Modifier.weight(1f, fill = false).padding(end = 8.dp))
                    if (vm.defaultSection?.let { nb.find(it) } != null) DefaultTag()
                }
            }
            item {
                Box(Modifier.fillMaxWidth().height(height).background(rest).clickable(role = Role.Button) { onDialog(NavDialog.MoreNotebooks) }.padding(start = 16.dp), contentAlignment = Alignment.CenterStart) {
                    Text("More Notebooks", color = c.accent, fontSize = 17.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }
        AddButton("Notebook") { onDialog(NavDialog.NewNotebook) }
    }
}

@Composable
private fun NavIcon(icon: ImageVector, tint: Color) {
    Box(Modifier.width(56.dp), contentAlignment = Alignment.Center) {
        Icon(icon, contentDescription = null, tint = tint, modifier = Modifier.size(24.dp))
    }
}

@Composable
private fun SectionsColumn(vm: AppViewModel, modifier: Modifier, narrow: Boolean = false, onDialog: (NavDialog) -> Unit) {
    val c = LocalChrome.current
    val folder = vm.navFolder?.let(vm::node) ?: vm.navNotebook?.let(vm::node)
    val inGroup = folder != null && !folder.isNotebook
    val children = folder?.children?.filter { it.isSection || it.isGroup }.orEmpty()
    Column(modifier) {
        LazyColumn(Modifier.weight(1f)) {
            if (narrow) {
                item { SmallHeading("SECTIONS") }
            } else if (inGroup) {
                item {
                    NavRow(selected = false, held = false, onClick = { vm.back() }, onLongClick = null) {
                        Box(Modifier.width(36.dp), contentAlignment = Alignment.Center) {
                            Icon(NoteIcons.Back, contentDescription = "Back", tint = c.accent, modifier = Modifier.size(22.dp))
                        }
                        RowText(folder.title, bold = true, modifier = Modifier.padding(end = 8.dp))
                    }
                }
            }
            itemsIndexed(children, key = { _, n -> n.path }) { i, node ->
                val colour = NoteColors.of(node.color, i, c.dark)
                val on = vm.navSection == node.path
                val tint = if (c.dark) c.selected else lerp(Color.White, colour, 0.2f)
                NavRow(on, held = vm.selection?.path == node.path, selectedColor = tint, dragNode = node, dragged = true, onClick = {
                    if (node.isGroup) vm.selectFolder(node) else vm.selectSection(node.path)
                }, onLongClick = { vm.selection = node }) {
                    if (node.isGroup) {
                        Box(Modifier.width(39.dp), contentAlignment = Alignment.Center) {
                            Icon(NoteIcons.Folder, contentDescription = "Section group", tint = colour, modifier = Modifier.size(22.dp))
                        }
                    } else {
                        Spacer(Modifier.width(13.dp))
                        // The section's coloured tab.
                        Box(Modifier.width(10.dp).height(32.dp).background(colour, RoundedCornerShape(topStart = 5.dp, bottomStart = 5.dp, topEnd = 2.dp, bottomEnd = 2.dp)))
                        Spacer(Modifier.width(16.dp))
                    }
                    RowText(node.title, bold = on, modifier = Modifier.weight(1f, fill = false).padding(end = 8.dp))
                    if (node.path == vm.defaultSection) DefaultTag()
                }
            }
        }
        AddButton("Section", enabled = vm.navNotebook != null) { onDialog(NavDialog.NewSection) }
    }
}

@Composable
private fun PagesColumn(vm: AppViewModel, modifier: Modifier) {
    val section = vm.navSection?.let(vm::node)
    val pages = section?.pagesWithDepth().orEmpty()
    val open = vm.lastPage
    Column(modifier) {
        LazyColumn(Modifier.weight(1f)) {
            items(pages, key = { it.first.path }) { (page, depth) ->
                val on = page.path == open
                NavRow(on, held = vm.selection?.path == page.path, dragNode = page, dragged = true, onClick = { vm.openPage(page.path, fromRecent = false) }, onLongClick = { vm.selection = page }) {
                    Spacer(Modifier.width(16.dp + 16.dp * depth))
                    RowText(page.title.ifBlank { "Untitled page" }, bold = on, modifier = Modifier.padding(end = 8.dp))
                }
            }
        }
        AddButton("Page", enabled = section != null) { vm.createPage() }
    }
}

/** Recent Pages: the pages opened lately, with where each one lives. */
@Composable
private fun RecentColumn(vm: AppViewModel, modifier: Modifier, narrow: Boolean = false) {
    val c = LocalChrome.current
    Column(modifier) {
        if (narrow) {
            LazyColumn(Modifier.weight(1f).padding(top = 4.dp)) {
                items(vm.recent, key = { it }) { path ->
                    val page = vm.node(path) ?: return@items
                    val place = listOfNotNull(vm.notebookOf(path)?.title, vm.sectionOf(path)?.title).joinToString(" >> ")
                    RecentRow(page.title.ifBlank { "Untitled page" }, place, held = vm.selection?.path == path, onClick = { vm.openPage(path, fromRecent = true) }, onLongClick = { vm.selection = page })
                }
            }
            AddButton("Page") { vm.createPage() }
            return@Column
        }
        Banner("Recent Pages")
        LazyColumn(Modifier.weight(1f)) {
            items(vm.recent, key = { it }) { path ->
                val page = vm.node(path) ?: return@items
                val section = vm.sectionOf(path)
                val sectionIndex = section?.let { s -> vm.parentOf(s.path)?.children?.indexOf(s) } ?: 0
                PageHitRow(
                    title = page.title.ifBlank { "Untitled page" },
                    query = "",
                    place = listOfNotNull(section?.title, vm.notebookOf(path)?.title).joinToString(" · "),
                    colour = NoteColors.of(section?.color, sectionIndex, c.dark),
                    selected = path == vm.lastPage,
                    held = vm.selection?.path == path,
                    onClick = { vm.openPage(path, fromRecent = true) },
                    onLongClick = { vm.selection = page },
                )
            }
        }
        AddButton("Page") { vm.createPage() }
    }
}

/** A page in a list of results or recent pages: an icon in its section's colour, its title and where it is. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun PageHitRow(
    title: String,
    query: String,
    place: String,
    colour: Color,
    selected: Boolean,
    held: Boolean = false,
    onClick: () -> Unit,
    onLongClick: (() -> Unit)? = null,
) {
    val c = LocalChrome.current
    Row(
        Modifier.fillMaxWidth().background(if (held) c.menuSelected else if (selected) c.selected else Color.Transparent)
            .combinedClickable(role = Role.Button, onClick = onClick, onLongClick = onLongClick)
            .padding(vertical = 9.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        NavIcon(NoteIcons.Page, colour)
        Column(Modifier.weight(1f).padding(end = 12.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(
                markMatch(title, query, if (c.dark) Color(0xFF4A4A4A) else Color(0xFFE1E1E1)),
                color = c.navText,
                fontSize = 16.sp,
                fontWeight = if (selected) FontWeight.Bold else null,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (place.isNotBlank()) Text(place, color = c.muted, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
        }
    }
}

/** [text] with every [query] in it on a grey band. */
fun markMatch(text: String, query: String, band: Color) = androidx.compose.ui.text.buildAnnotatedString {
    append(text)
    if (query.isBlank()) return@buildAnnotatedString
    var from = 0
    while (true) {
        val at = text.indexOf(query, from, ignoreCase = true)
        if (at < 0) break
        addStyle(androidx.compose.ui.text.SpanStyle(background = band), at, at + query.length)
        from = at + query.length
    }
}

/** The slice of the page at the right edge: a tap goes back to it. */
@Composable
private fun Peek(vm: AppViewModel, modifier: Modifier) {
    val c = LocalChrome.current
    val last = vm.lastPage
    Box(
        modifier.background(c.page).then(if (last != null) Modifier.clickable(onClickLabel = "Back to the page") { vm.openPage(last, fromRecent = vm.fromRecent) } else Modifier),
    )
}

@Composable
private fun NavDialogs(vm: AppViewModel, dialog: NavDialog?, close: () -> Unit) {
    when (dialog) {
        null -> {}
        NavDialog.NewNotebook -> NameDialog("Create a new notebook", "Notebook name", "", "Create", vm::createNotebook, close)
        NavDialog.NewSection -> NameDialog("Create a new section", "Section name", "", "Create", vm::createSection, close)
        NavDialog.NewGroup -> NameDialog("Create a new section group", "Section group name", "", "Create", vm::createGroup, close)
        is NavDialog.Rename -> {
            val what = when {
                dialog.node.isNotebook -> "notebook"
                dialog.node.isGroup -> "section group"
                dialog.node.isSection -> "section"
                else -> "page"
            }
            // a page's title is free text; the other names follow the name rules
            NameDialog(
                "Rename $what", "${what.replaceFirstChar { it.uppercase() }} name", dialog.node.title, "Rename", { vm.rename(dialog.node.path, it) }, close,
                check = if (dialog.node.isPage) { _ -> null } else ::nameProblem,
            )
        }
        is NavDialog.Colour -> ColourDialog(onPick = { vm.recolor(dialog.node.path, it) }, onDismiss = close)
        is NavDialog.CopyMove -> CopyMoveDialog(vm.tree, dialog.node, onDone = { to, move -> vm.copyOrMove(dialog.node, to, move) }, onDismiss = close)
        is NavDialog.Delete -> {
            val what = if (dialog.node.isPage) "page" else if (dialog.node.isGroup) "section group" else "section"
            AppDialog(
                title = "Delete $what?",
                onDismiss = close,
                confirm = "Delete",
                onConfirm = { vm.delete(dialog.node); close() },
            ) {
                Text(
                    "\"${dialog.node.title.ifBlank { "Untitled page" }}\" goes to the notebook's recycle bin, where it can be brought back from the desktop app.",
                    color = LocalChrome.current.navText,
                )
            }
        }
        NavDialog.MoreNotebooks -> MoreNotebooksDialog(vm, close)
    }
}

/** Notebooks that are put away in the notebooks folder, and the Welcome notebook, to open again. */
@Composable
private fun MoreNotebooksDialog(vm: AppViewModel, close: () -> Unit) {
    val c = LocalChrome.current
    // Read off the main thread; null until it is.
    val closed by produceState<List<String>?>(null) { value = vm.closedNotebooks() }
    AppDialog(title = "More notebooks", onDismiss = close, confirm = "Close", dismiss = null, onConfirm = close) {
        // Scrolls when there are more closed notebooks than the dialog has room for.
        Column(Modifier.verticalScroll(rememberScrollState())) {
            for (path in closed.orEmpty()) {
                Text(
                    java.io.File(path).name,
                    color = c.navText,
                    fontSize = 16.sp,
                    modifier = Modifier.fillMaxWidth().clickable { vm.reopenNotebook(path); close() }.padding(vertical = 12.dp),
                )
            }
            if (closed?.isEmpty() == true) Text("Every notebook in the notebooks folder is open.", color = c.muted, modifier = Modifier.padding(bottom = 8.dp))
            Text("Add the Welcome notebook", color = c.accent, fontSize = 16.sp, modifier = Modifier.padding(top = 8.dp, bottom = 4.dp))
            Row {
                TextButton(onClick = { vm.addWelcome("html"); close() }) { Text("AS HTML", color = c.accent) }
                TextButton(onClick = { vm.addWelcome("cmgfm"); close() }) { Text("AS MARKDOWN", color = c.accent) }
            }
        }
    }
}

@Composable
fun ColourDialog(onPick: (String) -> Unit, onDismiss: () -> Unit) {
    val c = LocalChrome.current
    AppDialog(title = "Colour", onDismiss = onDismiss, confirm = "No colour", onConfirm = { onPick("none"); onDismiss() }) {
        Column {
            for (row in NoteColors.names.chunked(5)) {
                Row(Modifier.padding(vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    for (name in row) {
                        Box(
                            Modifier.size(40.dp).background(NoteColors.of(name, 0, c.dark), CircleShape)
                                .clickable(onClickLabel = name) { onPick(name); onDismiss() },
                        )
                    }
                }
            }
        }
    }
}

/**
 * Copy/Move page: every section of the open notebooks, under its notebook's name. As Organize
 * (from the page's menu) it says where the page is now, starts on that section, and moves only.
 */
@Composable
fun CopyMoveDialog(
    tree: List<TreeNode>,
    page: TreeNode,
    onDone: (String, Boolean) -> Unit,
    onDismiss: () -> Unit,
    organize: Boolean = false,
    place: String = "",
    section: String? = null,
) {
    val c = LocalChrome.current
    var picked by remember { mutableStateOf(if (organize) section else null) }
    // Each section with its depth and its place among its siblings, which picks its colour
    // as the sections column does. A notebook's name row has depth -1.
    data class Row3(val node: TreeNode, val depth: Int, val index: Int)
    fun sections(n: TreeNode, depth: Int): List<Row3> =
        n.children.filter { it.isSection || it.isGroup }.withIndex()
            .flatMap { (i, child) -> if (child.isGroup) sections(child, depth + 1) else listOf(Row3(child, depth, i)) }
    val rows = tree.filter { !it.readOnly }.flatMap { nb -> listOf(Row3(nb, -1, 0)) + sections(nb, 0) }
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = if (c.dark) Color(0xFF2B2B2B) else Color.White,
        shape = androidx.compose.foundation.shape.RoundedCornerShape(4.dp),
        title = { Text(if (organize) "Organize" else "Copy or move page", fontSize = 20.sp, fontWeight = FontWeight.Medium, color = c.navText) },
        text = {
            LazyColumn(Modifier.heightIn(max = 360.dp)) {
                if (organize && place.isNotBlank()) {
                    item { Text("Now in $place", color = c.muted, fontSize = 14.sp, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(bottom = 4.dp)) }
                }
                items(rows.size) { i ->
                    val (n, depth, index) = rows[i]
                    if (depth < 0) {
                        Text(n.title, color = c.muted, fontSize = 13.sp, fontWeight = FontWeight.Medium, modifier = Modifier.padding(top = 12.dp, bottom = 4.dp))
                    } else {
                        val on = picked == n.path
                        Row(
                            Modifier.fillMaxWidth().height(44.dp).background(if (on) c.selected else Color.Transparent)
                                .clickable(role = Role.RadioButton) { picked = n.path }.padding(start = (8 + depth * 16).dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Box(Modifier.size(width = 6.dp, height = 22.dp).background(NoteColors.of(n.color, index, c.dark)))
                            Spacer(Modifier.width(12.dp))
                            Text(n.title, color = c.navText, fontSize = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                    }
                }
            }
        },
        confirmButton = {
            Row {
                for ((label, move) in if (organize) listOf("Move" to true) else listOf("Copy" to false, "Move" to true)) {
                    // A page is not moved into the section it is already in.
                    val ok = picked != null && !(move && (page.path.substringBeforeLast('/') == picked || picked == section))
                    TextButton(enabled = ok, onClick = { picked?.let { onDone(it, move) }; onDismiss() }) {
                        Text(label.uppercase(), color = if (ok) c.accent else c.muted, fontWeight = FontWeight.Medium)
                    }
                }
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("CANCEL", color = c.accent, fontWeight = FontWeight.Medium) } },
    )
}

/**
 * A narrow phone's lists, one at a time: the notebooks (with Recent Pages above them), a
 * notebook's or group's sections, a section's pages, or the recent pages. The bar names the
 * list, and its arrow walks back up.
 */
@Composable
private fun NarrowNav(vm: AppViewModel, held: TreeNode?, onDialog: (NavDialog) -> Unit) {
    val c = LocalChrome.current
    val list = vm.narrowShown
    val folder = vm.navFolder?.let(vm::node) ?: vm.navNotebook?.let(vm::node)
    val title = when (list) {
        NarrowList.Notebooks -> "NoteCraft"
        NarrowList.Recent -> "Recent Pages"
        NarrowList.Sections -> folder?.title.orEmpty()
        NarrowList.Pages -> vm.navSection?.let(vm::node)?.title.orEmpty()
    }
    Column(Modifier.fillMaxSize().background(if (list == NarrowList.Notebooks) c.notebooks else c.column)) {
        if (held != null) {
            ActionBar(vm, held, onDialog)
        } else {
            val up = list != NarrowList.Notebooks
            TopBar(title, navIcon = if (up) NoteIcons.Arrow else null, navLabel = "Back", onNav = if (up) ({ vm.back() }) else null) {
                BarIcon(NoteIcons.Search, "Search") { vm.open(Screen.Search) }
                BarMenu(
                    listOf(
                        "New section group" to { onDialog(NavDialog.NewGroup) },
                        "Refresh" to { vm.refresh() },
                        "Settings" to { vm.open(Screen.Settings) },
                    ),
                    enabled = { it != "New section group" || vm.navNotebook != null },
                )
            }
        }
        val full = Modifier.weight(1f).fillMaxWidth()
        when (list) {
            NarrowList.Notebooks -> NotebooksColumn(vm, full, narrow = true, onDialog = onDialog)
            NarrowList.Recent -> RecentColumn(vm, full.background(c.column), narrow = true)
            NarrowList.Sections -> SectionsColumn(vm, full, narrow = true, onDialog = onDialog)
            NarrowList.Pages -> PagesColumn(vm, full)
        }
    }
}

/** The small grey "Default" after the default section and its notebook. */
@Composable
private fun DefaultTag() {
    val c = LocalChrome.current
    Text("Default", color = if (c.dark) Color(0xFF6E6E6E) else Color(0xFF919191), fontSize = 13.sp, maxLines = 1, modifier = Modifier.padding(end = 12.dp))
}

/** A small grey heading over a list, in capitals. */
@Composable
private fun SmallHeading(text: String) {
    Text(text, color = LocalChrome.current.muted, fontSize = 13.sp, modifier = Modifier.padding(start = 16.dp, top = 8.dp, bottom = 6.dp))
}

/** A recent page on a narrow phone: its title over where it lives, notebook first. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun RecentRow(title: String, place: String, held: Boolean, onClick: () -> Unit, onLongClick: () -> Unit) {
    val c = LocalChrome.current
    Column(
        Modifier.fillMaxWidth().background(if (held) c.menuSelected else Color.Transparent)
            .combinedClickable(role = Role.Button, onClick = onClick, onLongClick = onLongClick)
            .padding(start = 17.dp, end = 16.dp, top = 9.dp, bottom = 9.dp),
    ) {
        Text(title, color = c.navText, fontSize = 15.sp, lineHeight = 22.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (place.isNotBlank()) {
            Text(place, color = c.muted, fontSize = 12.sp, lineHeight = 16.sp, maxLines = 1, overflow = TextOverflow.MiddleEllipsis, modifier = Modifier.padding(top = 4.dp))
        }
    }
}
