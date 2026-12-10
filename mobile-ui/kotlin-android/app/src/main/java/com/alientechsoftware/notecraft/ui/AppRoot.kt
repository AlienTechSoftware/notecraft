package com.alientechsoftware.notecraft.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay

@Composable
fun AppRoot(vm: AppViewModel) {
    val c = LocalChrome.current
    val snackbar = remember { SnackbarHostState() }
    LaunchedEffect(vm.message) {
        vm.message?.let {
            snackbar.showSnackbar(it)
            vm.message = null
        }
    }
    val narrow = isNarrow()
    SideEffect { vm.narrowLayout = narrow }
    val canGoBack = vm.stack.size > 1 || vm.selection != null || (vm.navFolder != null && vm.navFolder != vm.navNotebook) ||
        (narrow && vm.narrowList != NarrowList.Notebooks)
    BackHandler(enabled = canGoBack) { vm.back() }
    Column(Modifier.fillMaxSize().background(c.column)) {
        StatusStrip()
        Box(Modifier.weight(1f).fillMaxWidth().navigationBarsPadding().windowInsetsPadding(WindowInsets.displayCutout.only(WindowInsetsSides.Horizontal))) {
            when {
                vm.loading -> Loading()
                else -> when (val s = vm.screen) {
                    Screen.Nav -> NavScreen(vm)
                    is Screen.Page -> vm.editor?.let { PageScreen(vm, it) } ?: Loading()
                    Screen.Search -> SearchScreen(vm)
                    Screen.Settings -> SettingsScreen(vm)
                }
            }
            SnackbarHost(snackbar, Modifier.align(Alignment.BottomCenter).padding(16.dp))
        }
    }
}

@Composable
private fun Loading() {
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator(color = LocalChrome.current.accent) }
}

/**
 * Search: the bar becomes a field with a back arrow and a round clear button; the pages found are
 * listed under a heading for the matches in their titles and one for the matches in their text.
 * Opened from a page, the results take a narrow column and the page stays in view beside them,
 * laid out as before and cut off at the right, not set again in the narrower room.
 */
@Composable
private fun SearchScreen(vm: AppViewModel) {
    val c = LocalChrome.current
    val focus = remember { FocusRequester() }
    var query by remember { mutableStateOf(vm.searchQuery) }
    LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }
    // Searches a moment after the typing stops.
    LaunchedEffect(query) {
        delay(250)
        vm.search(query)
    }
    Column(Modifier.fillMaxSize().background(c.column)) {
        val field = if (c.dark) Color(0xFF303030) else Color.White
        Row(Modifier.fillMaxWidth().height(barHeight()).background(c.bar).padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Row(
                Modifier.weight(1f).height(48.dp).clip(RoundedCornerShape(3.dp)).background(field),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(Modifier.size(50.dp, 48.dp).clickable(role = Role.Button, onClickLabel = "Back") { vm.back() }, contentAlignment = Alignment.Center) {
                    Icon(NoteIcons.Arrow, contentDescription = "Back", tint = c.navText, modifier = Modifier.size(24.dp))
                }
                Box(Modifier.weight(1f).padding(start = 16.dp), contentAlignment = Alignment.CenterStart) {
                    if (query.isEmpty()) Text("Search", color = c.muted, fontSize = 17.sp)
                    BasicTextField(
                        value = query,
                        onValueChange = { query = it },
                        singleLine = true,
                        textStyle = TextStyle(fontSize = 17.sp, color = c.navText),
                        cursorBrush = SolidColor(c.accent),
                        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                        keyboardActions = KeyboardActions(onSearch = { vm.search(query) }),
                        modifier = Modifier.fillMaxWidth().focusRequester(focus),
                    )
                }
                if (query.isNotEmpty()) {
                    Box(Modifier.size(60.dp, 48.dp).clickable(role = Role.Button, onClickLabel = "Clear") { query = "" }, contentAlignment = Alignment.Center) {
                        // A filled round button with the cross cut out of it.
                        Box(Modifier.size(20.dp).background(if (c.dark) Color(0xFF6E6E6E) else Color(0xFF8A8886), CircleShape), contentAlignment = Alignment.Center) {
                            Icon(NoteIcons.Close, contentDescription = "Clear", tint = field, modifier = Modifier.size(14.dp))
                        }
                    }
                }
            }
        }
        val q = vm.searchQuery
        val inTitle = vm.searchHits.filter { q.isNotBlank() && it.title.contains(q, ignoreCase = true) }
        val inText = vm.searchHits - inTitle.toSet()
        val beside = vm.editor.takeIf { !isNarrow() && vm.stack.getOrNull(vm.stack.lastIndex - 1) is Screen.Page }
        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
        val full = maxWidth
        Row(Modifier.fillMaxSize()) {
        LazyColumn(if (beside != null) Modifier.width(159.dp).fillMaxHeight() else Modifier.weight(1f)) {
            for ((heading, hits) in listOf("In title" to inTitle, "In page text" to inText)) {
                if (hits.isEmpty()) continue
                item(key = heading) {
                    Text(
                        "${heading.uppercase()}: $q (${hits.size})",
                        color = c.muted,
                        fontSize = 15.sp,
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier.padding(start = 20.dp, top = 17.dp, end = 12.dp, bottom = 6.dp),
                    )
                }
                items(hits, key = { heading + it.path }) { hit ->
                    val section = vm.sectionOf(hit.path)
                    val index = section?.let { s -> vm.parentOf(s.path)?.children?.indexOf(s) } ?: 0
                    PageHitRow(
                        title = hit.title.ifBlank { "Untitled page" },
                        query = q,
                        place = listOfNotNull(section?.title, vm.notebookOf(hit.path)?.title).joinToString(" · "),
                        colour = NoteColors.of(section?.color, index, c.dark),
                        selected = false,
                        onClick = {
                            vm.back()
                            vm.openPage(hit.path, fromRecent = false)
                        },
                    )
                }
            }
            if (q.isNotBlank() && vm.searchHits.isEmpty()) {
                item { Text("No pages found.", color = c.muted, fontSize = 15.sp, modifier = Modifier.padding(16.dp)) }
            }
        }
        if (beside != null) {
            Box(Modifier.width(1.dp).fillMaxHeight().background(c.divider))
            Box(Modifier.weight(1f).fillMaxHeight().clipToBounds()) {
                PagePreview(vm, beside, Modifier.wrapContentWidth(Alignment.Start, unbounded = true).width(full).fillMaxHeight())
            }
        }
        }
        }
    }
}

/** Settings: the theme, how new pages are written, the Welcome notebook, and About. */
@Composable
private fun SettingsScreen(vm: AppViewModel) {
    val c = LocalChrome.current
    var themeDialog by remember { mutableStateOf(false) }
    var formatDialog by remember { mutableStateOf(false) }
    var welcomeDialog by remember { mutableStateOf(false) }
    // The Welcome notebook was asked for by Help and Support: its how-to pages open once it's in.
    var welcomeForHelp by remember { mutableStateOf(false) }
    var about by remember { mutableStateOf(false) }
    var privacy by remember { mutableStateOf(false) }
    val themeName = mapOf("light" to "Light", "dark" to "Dark", "system" to "System Default")
    Column(Modifier.fillMaxSize().background(c.column)) {
        TopBar("Settings", navIcon = NoteIcons.Arrow, navLabel = "Back", onNav = { vm.back() })
        // Theme comes last, as phone note apps list it.
        LazyColumn(contentPadding = PaddingValues(top = 4.dp)) {
            item { SettingRow("New pages are written as", if (vm.defaultFormat == "cmgfm") "Markdown" else "HTML") { formatDialog = true } }
            item { SettingRow("Add the Welcome notebook", "What NoteCraft can do, in many languages") { welcomeDialog = true } }
            item { SettingRow("Notebooks folder", vm.notebooksFolder, onClick = null) }
            item {
                SettingRow("Help and Support", "How-to pages in the Welcome notebook") {
                    if (!vm.openHelp()) {
                        welcomeForHelp = true
                        welcomeDialog = true
                    }
                }
            }
            item { SettingRow("About", "Version ${com.alientechsoftware.notecraft.BuildConfig.VERSION_NAME}") { about = true } }
            item { SettingRow("Privacy", "No account, no internet access") { privacy = true } }
            item { SettingRow("Theme", themeName[vm.themeMode] ?: "System Default") { themeDialog = true } }
        }
    }
    if (themeDialog) {
        ListDialog("Theme", listOf("light", "dark", "system"), { themeName[it] ?: it }, selected = vm.themeMode, onPick = vm::setTheme) { themeDialog = false }
    }
    if (formatDialog) {
        ListDialog("New pages are written as", listOf("html", "cmgfm"), { if (it == "cmgfm") "Markdown" else "HTML" }, selected = vm.defaultFormat, onPick = { vm.setDefaultFormat(it) }) { formatDialog = false }
    }
    if (welcomeDialog) {
        val close = {
            welcomeDialog = false
            welcomeForHelp = false
        }
        AppDialog("Add the Welcome notebook", onDismiss = close, confirm = "HTML", dismiss = null, onConfirm = {
            vm.addWelcome("html", thenHelp = welcomeForHelp)
            close()
            vm.back()
        }) {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (welcomeForHelp) Text("Help is a section of the Welcome notebook, which isn't on this phone yet.", color = c.navText)
                Text("Its pages can be kept as HTML or as Markdown files; both look the same here.", color = c.navText)
                Text(
                    "AS MARKDOWN",
                    color = c.accent,
                    fontWeight = FontWeight.Medium,
                    modifier = Modifier.clickable {
                        vm.addWelcome("cmgfm", thenHelp = welcomeForHelp)
                        close()
                        vm.back()
                    }.padding(vertical = 8.dp),
                )
            }
        }
    }
    if (privacy) {
        AppDialog("Privacy", onDismiss = { privacy = false }, confirm = "OK", dismiss = null, onConfirm = { privacy = false }) {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("NoteCraft can't reach the internet: it doesn't have Android's permission to. It has no account, shows no ads and keeps no record of how you use it.", color = c.navText)
                Text(
                    "Your notebooks are ordinary files in the notebooks folder on this phone. They leave it only when you send, share or open something in another app, or in the phone's own backup when that is turned on.",
                    color = c.navText,
                )
                Text("The microphone is used only while you record audio on a page.", color = c.muted)
            }
        }
    }
    if (about) {
        AppDialog("NoteCraft", onDismiss = { about = false }, confirm = "OK", dismiss = null, onConfirm = { about = false }) {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Version ${com.alientechsoftware.notecraft.BuildConfig.VERSION_NAME}", color = c.navText)
                Text("Notebooks are folders of ordinary HTML and Markdown pages, kept in the notebooks folder.", color = c.muted)
                Text("NoteCraft is open source (MIT or Apache-2.0) and not affiliated with Microsoft.", color = c.muted, fontSize = 13.sp)
            }
        }
    }
}

@Composable
private fun SettingRow(title: String, value: String, onClick: (() -> Unit)?) {
    val c = LocalChrome.current
    Column(
        Modifier.fillMaxWidth().then(if (onClick != null) Modifier.clickable(role = Role.Button, onClick = onClick) else Modifier)
            .padding(horizontal = 18.dp, vertical = 12.dp),
    ) {
        Text(title, color = c.navText, fontSize = 18.sp, lineHeight = 22.sp)
        if (value.isNotBlank()) Text(value, color = if (c.dark) Color(0xFFACACAC) else c.muted, fontSize = 12.sp, lineHeight = 16.sp)
    }
}

@Suppress("unused")
private fun Modifier.fullHeight() = fillMaxHeight()
