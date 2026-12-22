package com.alientechsoftware.notecraft.ui

import android.app.Application
import android.content.Context
import android.net.Uri
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.alientechsoftware.notecraft.core.LinkTarget
import com.alientechsoftware.notecraft.engine.Block
import com.alientechsoftware.notecraft.engine.Nib
import com.alientechsoftware.notecraft.engine.NoteCraftEngine
import com.alientechsoftware.notecraft.engine.SearchHit
import com.alientechsoftware.notecraft.engine.Span
import com.alientechsoftware.notecraft.engine.TreeNode
import java.io.File
import java.io.InputStream
import java.io.OutputStream
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/** Where the app is. The columns of notebooks, sections and pages are the home screen. */
sealed interface Screen {
    data object Nav : Screen
    data class Page(val path: String) : Screen
    data object Search : Screen
    data object Settings : Screen
}

class AppViewModel(app: Application) : AndroidViewModel(app) {
    private var engine: NoteCraftEngine? = null
    private val prefs = app.getSharedPreferences("notecraft", Context.MODE_PRIVATE)

    init {
        // The DRAW tab's pens as they were left (colours and widths picked on the tab).
        val rack = InkLayer.rackFrom(prefs.getString("rack", null))
        InkLayer.RACK.clear()
        InkLayer.RACK.addAll(rack)
    }

    /** A pen on the DRAW tab given another colour or width; kept for next time. */
    fun setNib(index: Int, nib: Nib) {
        if (index !in InkLayer.RACK.indices || InkLayer.RACK[index].tool != nib.tool) return
        InkLayer.RACK[index] = nib
        prefs.edit().putString("rack", InkLayer.rackJson(InkLayer.RACK)).apply()
    }

    // One file operation at a time: a save, an open and a refresh never overlap.
    @OptIn(ExperimentalCoroutinesApi::class)
    private val files = Dispatchers.IO.limitedParallelism(1)

    var tree by mutableStateOf<List<TreeNode>>(emptyList())
        private set
    val stack = mutableStateListOf<Screen>(Screen.Nav)
    var loading by mutableStateOf(true)
        private set
    var message by mutableStateOf<String?>(null)
    var editor by mutableStateOf<PageEditor?>(null)
        private set
    var searchHits by mutableStateOf<List<SearchHit>>(emptyList())
        private set
    var searchQuery by mutableStateOf("")
    var notebooksFolder by mutableStateOf("")
        private set

    /** The notebook open in the columns; null shows Recent Pages. */
    var navNotebook by mutableStateOf<String?>(null)
        private set

    /** The notebook or section group whose sections the second column lists. */
    var navFolder by mutableStateOf<String?>(null)
        private set

    /** The section whose pages the third column lists. */
    var navSection by mutableStateOf<String?>(null)
        private set

    /** The default section ("Set as default"): pages made from Recent Pages go there. */
    var defaultSection by mutableStateOf<String?>(null)
        private set

    /** On a narrow phone, the one list on screen. */
    var narrowList by mutableStateOf(NarrowList.Notebooks)
        private set

    /** The list a narrow phone shows: [narrowList], or Recent Pages when its section or notebook is gone. */
    val narrowShown: NarrowList
        get() = when {
            narrowList == NarrowList.Pages && navSection == null -> if (navNotebook == null) NarrowList.Recent else NarrowList.Sections
            narrowList == NarrowList.Sections && navNotebook == null -> NarrowList.Recent
            else -> narrowList
        }

    /** Set by the screen: whether it is a narrow phone's, so Back walks up the lists. */
    var narrowLayout = false

    /** Pages opened lately, newest first (kept between runs). */
    var recent by mutableStateOf(prefs.getString("recent", "").orEmpty().lines().filter { it.isNotBlank() })
        private set

    /** The node held down in the columns: the bar shows what can be done to it. */
    var selection by mutableStateOf<TreeNode?>(null)

    /** The page last open: the columns mark it, and the slice at their right goes back to it. */
    var lastPage by mutableStateOf<String?>(null)
        private set

    /** Whether the open page was reached from Recent Pages (the bar then says so). */
    var fromRecent by mutableStateOf(false)
        private set

    /** Light, dark, or as the phone is ("system"). */
    var themeMode by mutableStateOf(prefs.getString("theme", "system") ?: "system")
        private set

    /** The format new pages are written in: html or cmgfm. */
    var defaultFormat by mutableStateOf("html")
        private set

    private var saveJob: Job? = null
    private var inkJob: Job? = null

    /** One ink save at a time: each checks the file against what the last one wrote. */
    private val inkLock = Mutex()

    /** Page saves and renames, one at a time, so each checks against what the last one wrote. */
    private val saveLock = Mutex()

    val screen: Screen get() = stack.last()

    init {
        viewModelScope.launch {
            val opened = withContext(files) {
                runCatching {
                    NoteCraftEngine.open(getApplication()).also { e ->
                        e.followClock()
                        // The Welcome notebook payload, unpacked once per version; a failure only
                        // means the Welcome notebook cannot be added, so it is noted and passed over.
                        runCatching { e.prepareWelcome(getApplication()) }.onFailure { Log.w(TAG, "welcome payload", it) }
                    }
                }
            }
            opened.onSuccess { e ->
                engine = e
                notebooksFolder = e.notebooksFolder
                reloadTree()
                defaultSection = prefs.getString("defaultSection", null)
                // Open where the person left off: the last notebook, or the first one.
                val last = prefs.getString("notebook", null)
                val start = tree.firstOrNull { it.path == last } ?: tree.firstOrNull().takeIf { recent.isEmpty() }
                if (start != null) selectNotebook(start.path)
                narrowList = when {
                    navSection != null -> NarrowList.Pages
                    navNotebook != null -> NarrowList.Sections
                    else -> NarrowList.Recent
                }
                io { it.run("settings.default_format.get") }?.let { defaultFormat = if (jsonText(it).startsWith("cmgfm")) "cmgfm" else "html" }
                // Ready now: a shortcut, link or quick note that came while the notebooks were
                // read was held until here. The app opens on it, or else on the page it was left on.
                ready = true
                val asked = shortcut
                shortcut = null
                val linked = pendingLink
                pendingLink = null
                val quick = pendingQuick
                pendingQuick = null
                keepPending()
                val page = prefs.getString("page", null)?.takeIf { node(it)?.isPage == true }
                when {
                    quick != null -> makeQuickNote(quick)
                    linked != null -> followLink(linked)
                    asked != null -> openNode(asked)
                    page != null -> openPage(page, fromRecent = prefs.getBoolean("pageFromRecent", false))
                }
            }.onFailure { message = it.message ?: "NoteCraft could not open its notebooks folder." }
            loading = false
        }
    }

    private suspend fun <T> io(block: (NoteCraftEngine) -> T): T? {
        val e = engine ?: return null
        return withContext(files) {
            runCatching { block(e) }.onFailure {
                Log.w(TAG, "engine call failed", it)
                withContext(Dispatchers.Main) { message = it.message ?: "Something went wrong." }
            }.getOrNull()
        }
    }

    private suspend fun reloadTree() {
        // A listing that failed (the notebooks folder unreadable) keeps the last tree: nothing in
        // it is taken for gone, so the recent pages and the open page stay.
        tree = io { it.tree() } ?: return
        // What the columns show may have gone (deleted, or changed on disk): fall back.
        if (navNotebook?.let(::node) == null) navNotebook = null
        if (navFolder?.let(::node) == null) navFolder = navNotebook
        if (navSection?.let(::node) == null) navSection = null
        val gone = recent.filter { node(it) == null }
        if (gone.isNotEmpty()) keepRecent(recent - gone.toSet()) else publishRecent()
        val s = stack.last()
        if (s is Screen.Page && node(s.path) == null) {
            editor = null
            stack.removeAt(stack.lastIndex)
        }
    }

    fun node(path: String): TreeNode? = tree.firstNotNullOfOrNull { it.find(path) }

    /** The notebook a node is in. */
    fun notebookOf(path: String): TreeNode? = TreeNode.notebookOf(tree, path)

    /** The section a page is in, and the folders above it. */
    fun parentOf(path: String): TreeNode? = TreeNode.parentOf(tree, path)

    /** The section a page belongs to (a subpage's section, not its parent page). */
    fun sectionOf(path: String): TreeNode? {
        var p = parentOf(path)
        while (p != null && p.isPage) p = parentOf(p.path)
        return p
    }

    fun refresh() = viewModelScope.launch {
        io { it.refresh() }
        reloadTree()
    }

    fun open(screen: Screen) {
        if (screen is Screen.Page) {
            openPage(screen.path, fromRecent = false)
            return
        }
        selection = null
        stack.add(screen)
    }

    fun back(): Boolean {
        if (selection != null) {
            selection = null
            return true
        }
        if (stack.size <= 1) {
            // In the columns, Back leaves a section group before it leaves the app.
            val folder = navFolder
            val inGroup = folder != null && folder != navNotebook
            if (narrowLayout) {
                // One list at a time: pages, then sections (out of a group first), then notebooks.
                when (narrowShown) {
                    NarrowList.Pages -> narrowList = NarrowList.Sections
                    NarrowList.Sections -> if (inGroup) navFolder = parentOf(folder)?.path ?: navNotebook else narrowList = NarrowList.Notebooks
                    NarrowList.Recent -> narrowList = NarrowList.Notebooks
                    NarrowList.Notebooks -> return false
                }
                return true
            }
            if (inGroup) {
                navFolder = parentOf(folder)?.path ?: navNotebook
                return true
            }
            return false
        }
        if (stack.last() is Screen.Page) {
            closePage()
            prefs.edit().remove("page").apply()
        }
        stack.removeAt(stack.lastIndex)
        return true
    }

    /** The menu button on a page: the columns, with the page still at their right edge. */
    fun showNav() {
        while (stack.size > 1) back()
    }

    fun setTheme(mode: String) {
        themeMode = mode
        prefs.edit().putString("theme", mode).apply()
    }

    fun setDefaultFormat(format: String) = viewModelScope.launch {
        io { it.run("settings.default_format.set", mapOf("format" to format)) }?.let { defaultFormat = format }
    }

    fun demote(path: String, down: Boolean) = viewModelScope.launch {
        io { it.run(if (down) "node.demote" else "node.promote", mapOf("path" to path)) }
        reloadTree()
        selection = null
    }

    /**
     * The notebooks in the notebooks folder that aren't open (put away); none when the folder
     * can't be read. The folder is read off the main thread.
     */
    suspend fun closedNotebooks(): List<String> {
        val folder = notebooksFolder.takeIf { it.isNotBlank() } ?: return emptyList()
        val paths = tree.map { it.path }
        return withContext(Dispatchers.IO) {
            runCatching {
                val open = paths.mapNotNull { canonical(it) }.toSet()
                File(folder).listFiles().orEmpty()
                    .filter { it.isDirectory && !it.name.startsWith(".") && canonical(it.path) !in open }
                    .map { it.path }
                    .sorted()
            }.getOrDefault(emptyList())
        }
    }

    fun reopenNotebook(path: String) = viewModelScope.launch {
        io { it.run("notebook.open", mapOf("path" to path)) }
        reloadTree()
        val wanted = canonical(path) ?: return@launch
        tree.firstOrNull { canonical(it.path) == wanted }?.let { selectNotebook(it.path) }
    }

    /** A folder's own path with links and `..` worked out, or null when the phone can't say. */
    private fun canonical(path: String): String? = runCatching { File(path).canonicalPath }.getOrNull()

    // ---- the columns ----

    fun showRecent() {
        selection = null
        narrowList = NarrowList.Recent
        navNotebook = null
        navFolder = null
        navSection = null
    }

    fun selectNotebook(path: String) {
        selection = null
        narrowList = NarrowList.Sections
        navNotebook = path
        navFolder = path
        prefs.edit().putString("notebook", path).apply()
        // The section last open in it, or its first.
        val nb = node(path) ?: return
        val last = prefs.getString("section:$path", null)
        navSection = last?.takeIf { nb.find(it)?.isSection == true } ?: firstSection(nb)?.path
    }

    private fun firstSection(n: TreeNode): TreeNode? = n.children.firstOrNull { it.isSection }

    fun selectFolder(group: TreeNode) {
        selection = null
        navFolder = group.path
        // An empty group shows no section's pages, not those of the section shown before it.
        navSection = firstSection(group)?.path
    }

    fun selectSection(path: String) {
        selection = null
        narrowList = NarrowList.Pages
        navSection = path
        navNotebook?.let { prefs.edit().putString("section:$it", path).apply() }
    }

    private fun keepRecent(list: List<String>) {
        recent = list.take(30)
        prefs.edit().putString("recent", recent.joinToString("\n")).apply()
        publishRecent()
    }

    /** The recent-pages widget's list: each page's title and where it lives, newest first. */
    private fun publishRecent() {
        val pages = recent.take(20).mapNotNull { path ->
            val page = node(path) ?: return@mapNotNull null
            WidgetPage(path, page.title.ifBlank { "Untitled page" }, listOfNotNull(sectionOf(path)?.title, notebookOf(path)?.title).joinToString(" · "))
        }
        runCatching { RecentWidget.store(getApplication(), pages) }
    }

    // ---- pages ----

    fun openPage(path: String, fromRecent: Boolean = this.fromRecent) = viewModelScope.launch {
        selection = null
        // A page on show whose changes couldn't be written stays open, so they aren't lost by leaving it.
        if (!flushSave() && stack.any { it is Screen.Page }) return@launch
        val doc = io { it.openPage(path) } ?: return@launch
        val look = io { it.run("page.paper", mapOf("path" to path)) }?.let(::parseLook) ?: ("none" to null)
        val justify = io { it.run("page.justify", mapOf("path" to path)) }?.let(::jsonText).orEmpty()
        val columns = io { it.run("page.columns", mapOf("path" to path)) }?.let(::jsonText).orEmpty()
        val ink = io { it.openInk(path) }
        val ed = PageEditor(doc).also {
            it.paper = look.first
            it.pageColor = look.second
            it.loadJustify(justify)
            it.loadColumns(columns)
            it.ink = ink?.let { page -> InkLayer(page, doc.editable) }
        }
        // Ink the page's words don't name (drawn elsewhere, or the name lost) is named now and
        // saved so, as drawing would. Ink that couldn't all be read back is left as it is.
        if (ed.ink?.let { it.canDraw && it.strokes.isNotEmpty() } == true) ed.nameInk(true)
        editor = ed
        // Only now that the page is open: where Back from it goes, the page the columns mark,
        // and where the app opens next time.
        this@AppViewModel.fromRecent = fromRecent
        // Back from the page, a narrow phone shows the list it came from.
        narrowList = if (fromRecent) NarrowList.Recent else NarrowList.Pages
        lastPage = path
        prefs.edit().putString("page", path).putBoolean("pageFromRecent", fromRecent).apply()
        keepRecent(listOf(path) + (recent - path))
        // The columns follow the page, so going back shows where it lives.
        sectionOf(path)?.let { s ->
            if (navNotebook != null) {
                navNotebook = notebookOf(path)?.path
                navFolder = parentOf(s.path)?.path ?: navNotebook
                navSection = s.path
            }
        }
        if (stack.last() is Screen.Page) stack[stack.lastIndex] = Screen.Page(path) else stack.add(Screen.Page(path))
        if (ed.dirty) edited()
    }

    /** A command's text answer, which comes as a JSON string. */
    private fun jsonText(json: String): String = runCatching { org.json.JSONTokener(json).nextValue() as? String }.getOrNull() ?: json

    /** `page.paper` answers "paper colour [rules]". */
    private fun parseLook(json: String): Pair<String, String?> {
        val words = jsonText(json).trim().split(Regex("\\s+"))
        return (words.getOrNull(0) ?: "none") to words.getOrNull(1)?.takeIf { it != "none" }
    }

    private fun closePage() {
        val ed = editor ?: return
        viewModelScope.launch {
            // A page whose changes couldn't be written stays the editor: the next flush (the app
            // leaving, another page opening) tries again.
            val saved = flushSave()
            renameIfChanged(ed)
            if (saved && editor === ed) editor = null
            reloadTree()
        }
    }

    /** Called after every edit: saves a moment after the last one. */
    fun edited() {
        val ed = editor ?: return
        saveJob?.cancel()
        saveJob = viewModelScope.launch {
            delay(700)
            saveNow(ed)
            // The title is kept as it is typed too, so a process that is stopped loses nothing.
            if (renameIfChanged(ed)) reloadTree()
        }
    }

    /**
     * Writes the open page's ink and words now, strokes still being settled included. False when
     * something that needed writing couldn't be written (the engine says why).
     */
    suspend fun flushSave(): Boolean {
        val ed = editor
        // Strokes the engine is still settling go on first, so each is saved on its own page.
        settling.toList().forEach { it.join() }
        if (ed == null) return true
        if (editor === ed) {
            saveJob?.cancel()
            inkJob?.cancel()
        }
        val inked = ed.ink?.let { saveInk(ed, it) } ?: true
        return saveNow(ed) && inked
    }

    /** Strokes the pen finished that the engine is still settling. */
    private val settling = mutableListOf<Job>()

    /** A stroke the pen just finished: settled by the engine, then put on its page. */
    fun addStroke(raw: com.alientechsoftware.notecraft.engine.InkStroke, live: Any) {
        val ed = editor ?: return
        val layer = ed.ink ?: return
        settling.removeAll { it.isCompleted }
        settling += viewModelScope.launch {
            val done = io { it.finishStroke(raw) } ?: raw
            layer.add(done)
            // The plain line goes when its finished stroke is there, unless a new one began.
            layer.endLive(live)
            inkEdited(ed, layer)
        }
    }

    /** Called after every change to the ink: saves it a moment after the last one. */
    fun inkEdited() {
        val ed = editor ?: return
        inkEdited(ed, ed.ink ?: return)
    }

    private fun inkEdited(ed: PageEditor, layer: InkLayer) {
        // Once begun, a save finishes: stopped half way, the file would be written but not
        // known to be, and the next save would take it for someone else's change.
        if (editor !== ed || ed.ink !== layer) {
            // The page was left meanwhile: its ink is saved on it now.
            viewModelScope.launch { withContext(NonCancellable) { saveInk(ed, layer) } }
            return
        }
        inkJob?.cancel()
        inkJob = viewModelScope.launch {
            delay(500)
            withContext(NonCancellable) { saveInk(ed, layer) }
        }
    }

    /**
     * Writes the ink beside the page, then has the page's words name it, or stop naming it.
     * False when it needed writing and couldn't be.
     */
    private suspend fun saveInk(ed: PageEditor, layer: InkLayer): Boolean = inkLock.withLock {
        if (!layer.dirty || !layer.canDraw) return@withLock true
        val revision = layer.revision
        val strokes = layer.strokes.toList()
        val written = io { it.saveInk(ed.doc.path, strokes, layer.savedText) ?: NO_INK_FILE } ?: return@withLock false
        layer.savedText = written.takeUnless { it == NO_INK_FILE }
        layer.savedRevision = revision
        ed.nameInk(strokes.isNotEmpty())
        saveNow(ed)
    }

    /** The app came back: the clock may have changed zone or summer time since. */
    fun onResume() = viewModelScope.launch { io { it.followClock() } }

    /** The app went to the background: everything typed is written now. */
    fun onPause() = viewModelScope.launch {
        flushSave()
        // A title written here may have renamed the page's folder (#1093): the tree and the
        // recent-pages widget follow it now, not whenever the app next happens to reload.
        if (editor?.let { renameIfChanged(it) } == true) reloadTree()
    }

    /**
     * Writes what changed on the page. One save at a time, and once begun it finishes: a save
     * stopped half way (by the next keystroke, or by leaving the page) would have written the
     * page without knowing it had, and every later save would take the page for someone else's
     * change and be refused. False when the page had changes that couldn't be written.
     */
    private suspend fun saveNow(ed: PageEditor): Boolean = withContext(NonCancellable) { saveLock.withLock { writePage(ed) } }

    private suspend fun writePage(ed: PageEditor): Boolean {
        if (!ed.editable || !ed.dirty) return true
        val revision = ed.revision
        val blocks = ed.blocksForSave()
        val boxes = ed.boxes()
        // Alignment and the tables' looks live in the page's header by block position, so they
        // are written in the same save as the blocks they number (only when they changed): a
        // line put in above a table moves its widths and colours with it, and a cell given a
        // colour here keeps it on the desktop.
        val justify = ed.justifyLine()
        val columns = ed.columnsLine()
        val newJustify = justify.takeIf { it != ed.lastJustify }
        val newColumns = columns.takeIf { it != ed.lastColumns }
        val expected = ed.expectedBody
        val written = io { it.savePage(ed.doc, expected, blocks, boxes, newColumns, newJustify) } ?: return false
        ed.expectedBody = written
        ed.savedRevision = revision
        ed.lastJustify = justify
        ed.lastColumns = columns
        return true
    }

    /** Writes the page's title when it changed; true when it did. Like [saveNow], it finishes once begun. */
    private suspend fun renameIfChanged(ed: PageEditor): Boolean = withContext(NonCancellable) { saveLock.withLock { writeTitle(ed) } }

    private suspend fun writeTitle(ed: PageEditor): Boolean {
        val wanted = ed.title.trim()
        val was = ed.savedTitle.trim()
        if (wanted == was || !ed.editable) return false
        // The words as this page last wrote them (no save runs meanwhile: both hold the lock).
        val before = ed.expectedBody
        val from = ed.doc.path
        // Renaming renames the folder too (issue #1093): the answer is where
        // the page went, and everything kept by its old path follows it.
        val moved = io { it.runForPath("node.title", mapOf("path" to from, "title" to wanted)) } ?: return false
        adoptRenamed(from, moved, ed)
        ed.doc = ed.doc.copy(title = wanted, hasTitle = true)
        ed.savedTitle = wanted
        // Renaming moves the page's first heading too when it still said the old title. The open
        // page's heading moves with it, unless it was retyped meanwhile, and the next save checks
        // against the words as they are now, whatever was typed during the rename. Words changed
        // in any other way were changed by someone else: the next save's check still finds that.
        val now = io { it.openPage(ed.doc.path) }?.body ?: return true
        if (now != before && sameButFirstHeading(ed.doc.format, before, now)) {
            retitleFirstHeading(ed.blocks, was, wanted)
            ed.expectedBody = now
        }
        return true
    }

    /** VIEW > Paper and Page color: kept in the page's own header. */
    fun setLook(paper: String? = null, color: String? = null) {
        val ed = editor ?: return
        viewModelScope.launch {
            val params = buildMap {
                put("path", ed.doc.path)
                paper?.let { put("paper", it) }
                color?.let { put("color", it) }
            }
            io { it.run("page.paper", params) } ?: return@launch
            val look = io { it.run("page.paper", mapOf("path" to ed.doc.path)) }?.let(::parseLook) ?: return@launch
            ed.paper = look.first
            ed.pageColor = look.second
        }
    }

    /**
     * INSERT > Pictures and File: the file is copied into the page's folder; a picture is shown
     * after the caret's line, any other file is linked there by its name.
     */
    fun attach(uri: Uri, picture: Boolean) {
        val ed = editor ?: return
        viewModelScope.launch {
            flushSave()
            val app = getApplication<Application>()
            val name = withContext(Dispatchers.IO) { displayName(app, uri) } ?: if (picture) "picture.jpg" else "file"
            // Each file copied in has a folder of its own, so two of one name don't meet.
            val staging = scratchDir(app, "attach")
            try {
                val src = copyIntoPage(ed, uri, name, picture, staging) ?: return@launch
                val page = current(ed)
                if (picture) {
                    page.insertImage(src, name.substringBeforeLast('.'))
                } else {
                    val at = page.insertFile(name, src)
                    // A file whose pages the phone can draw: kept as it is, or printed out too.
                    if (page.blocks[at].fileCard?.printable == true && editor === page) insertAs = at
                }
                changedLater(page)
            } finally {
                withContext(NonCancellable + Dispatchers.IO) { staging.deleteRecursively() }
            }
        }
    }

    /**
     * Copies [uri] under [name] through [staging] into the page in [ed]'s folder. Gives its link
     * there, or null with [message] saying why.
     */
    private suspend fun copyIntoPage(ed: PageEditor, uri: Uri, name: String, picture: Boolean, staging: File): String? {
        val temp = stageAttachment(uri, name, picture, staging) ?: return null
        return attachStaged(ed, temp)
    }

    private suspend fun stageAttachment(uri: Uri, name: String, picture: Boolean, staging: File): File? {
        val app = getApplication<Application>()
        val temp = File(staging, name.replace(Regex("[\\\\/:*?\"<>|]"), "_"))
        // Copied no further than the store takes: a larger file doesn't fill the cache first.
        val copied = withContext(Dispatchers.IO) {
            runCatching {
                staging.mkdirs()
                app.contentResolver.openInputStream(uri)?.use { input -> temp.outputStream().use { copyAtMost(input, it, MAX_ATTACHMENT_BYTES) } }
            }.getOrNull()
        }
        if (copied != true) {
            message = when {
                copied == false -> if (picture) "That picture is too large to add." else "That file is too large to add."
                picture -> "That picture could not be read."
                else -> "That file could not be read."
            }
            return null
        }
        return temp
    }

    private suspend fun attachStaged(ed: PageEditor, temp: File): String? {
        val asset = io { it.run("page.attach", mapOf("path" to ed.doc.path, "source" to temp.absolutePath)) }
        return asset?.let { runCatching { org.json.JSONTokener(it).nextValue() as? String }.getOrNull() }
    }

    /**
     * Pictures dragged onto the page from another app (a screenshot's preview, a browser, a
     * gallery): each copied into the page's folder and put after the caret's line, in their order.
     * An item with no [Uri] (dragged text) is not a picture. [described] is the drag's own list of
     * types, for items whose source names none. [release] gives back the right to read the items,
     * once they are copied.
     */
    fun dropPictures(uris: List<Uri?>, described: List<String>, release: () -> Unit) {
        val ed = editor
        if (ed == null) {
            release()
            message = "Open a page first, then drop pictures onto it."
            return
        }
        // A page that opens read only does not save its pictures: none is copied into its folder.
        if (!ed.editable) {
            release()
            message = if (ed.doc.readOnly) "This page is locked read only." else "This page opens read only here, so pictures cannot be dropped onto it."
            return
        }
        viewModelScope.launch {
            val app = getApplication<Application>()
            val staging = scratchDir(app, "drop")
            try {
                val staged = mutableListOf<Pair<File, String>>()
                var others = 0
                var copyFailed = false
                for ((i, uri) in uris.withIndex()) {
                    if (uri == null || uri.scheme != "content") {
                        others++
                        continue
                    }
                    val (type, shown) = withContext(Dispatchers.IO) { runCatching { app.contentResolver.getType(uri) }.getOrNull() to displayName(app, uri) }
                    val extension = droppedPictureExtension(type, described)
                    if (extension == null) {
                        others++
                        continue
                    }
                    val name = shown?.takeIf { it.substringAfterLast('.', "").lowercase() in PICTURE_EXTENSIONS } ?: "${shown ?: "picture"}.$extension"
                    val temp = stageAttachment(uri, name, picture = true, File(staging, "$i"))
                    if (temp == null) {
                        copyFailed = true
                    } else {
                        staged += temp to name.substringBeforeLast('.')
                    }
                }
                if (staged.isNotEmpty()) {
                    if (!isDropTarget(ed)) {
                        message = "The editable page changed, so the dropped pictures were not added."
                        return@launch
                    }
                    if (!flushSave()) return@launch
                    val dropJob = coroutineContext[kotlinx.coroutines.Job]
                    withContext(NonCancellable) {
                        val attached = mutableListOf<Pair<String, String>>()
                        var inserted = false
                        try {
                            for ((temp, alt) in staged) {
                                if (dropJob?.isActive != true || !isDropTarget(ed)) break
                                val src = attachStaged(ed, temp)
                                if (src == null) {
                                    copyFailed = true
                                    continue
                                }
                                attached += src to alt
                            }
                            if (dropJob?.isActive != true || !isDropTarget(ed)) {
                                message = "The editable page changed, so the dropped pictures were not added."
                            } else if (attached.isNotEmpty()) {
                                ed.insertImages(attached)
                                inserted = true
                                changedLater(ed)
                            }
                        } finally {
                            if (!inserted) {
                                for ((src, _) in attached) {
                                    io { it.run("page.detach", mapOf("path" to ed.doc.path, "name" to src.removePrefix("assets/"))) }
                                }
                            }
                        }
                    }
                }
                if (others > 0 && !copyFailed && isDropTarget(ed)) {
                    message = "Only pictures can be dropped here from other apps for now."
                }
            } finally {
                release()
                withContext(NonCancellable + Dispatchers.IO) { staging.deleteRecursively() }
            }
        }
    }

    private fun isDropTarget(ed: PageEditor): Boolean =
        (screen as? Screen.Page)?.path == ed.doc.path && editor === ed && ed.editable

    /** A PDF just put on the page, whose card's index this is: the page asks how to insert it. */
    var insertAs by mutableStateOf<Int?>(null)

    /**
     * Printout: each page of the PDF whose card is at [index] drawn as a picture (at the desktop
     * app's size), kept in the page's folder by the bridge under the desktop's names, then put
     * after the card.
     */
    fun printOut(index: Int) {
        val ed = editor ?: return
        val card = ed.blocks.getOrNull(index)?.fileCard?.takeIf { it.printable } ?: return
        viewModelScope.launch {
            flushSave()
            val app = getApplication<Application>()
            // Each printout is drawn in a folder of its own, so two at once keep their pictures apart.
            val scratch = scratchDir(app, "printout")
            val links = try {
                val drawn = withContext(Dispatchers.IO) { runCatching { drawPrintout(File(ed.doc.path), card.src, scratch) }.getOrDefault(emptyList()) }
                if (drawn.isEmpty()) null else io { it.storePrintout(ed.doc.path, card.src, drawn.map { f -> f.absolutePath }) }
            } finally {
                withContext(NonCancellable + Dispatchers.IO) { scratch.deleteRecursively() }
            }
            val pages = links?.size ?: 0
            if (pages <= 0) {
                message = "That file could not be printed out."
                return@launch
            }
            // The page may have changed while the pages were drawn (or been opened again): the
            // card is looked for again.
            val page = current(ed)
            val at = if (page.blocks.getOrNull(index)?.fileCard?.src == card.src) index else page.blocks.indexOfFirst { it.fileCard?.src == card.src }
            if (at < 0) return@launch
            page.addPrintout(at, pages)
            changedLater(page)
        }
    }

    /**
     * Rotate Image: the picture turned a quarter clockwise is kept as a new file in the page's
     * folder and shown in its place (Undo goes back to the old file, which stays).
     */
    fun rotatePicture(index: Int) {
        val ed = editor ?: return
        val block = ed.blocks.getOrNull(index)?.takeIf { it.kind == "image" } ?: return
        viewModelScope.launch {
            flushSave()
            val app = getApplication<Application>()
            // Each turn in a folder of its own, so two pictures of one name don't meet.
            val scratch = scratchDir(app, "turn")
            try {
                val turned = withContext(Dispatchers.IO) { runCatching { turnPicture(File(ed.doc.path), block.src, scratch) }.getOrNull() }
                if (turned == null) {
                    message = "That picture could not be turned."
                    return@launch
                }
                val asset = io { it.run("page.attach", mapOf("path" to ed.doc.path, "source" to turned.absolutePath)) }
                val src = asset?.let { runCatching { org.json.JSONTokener(it).nextValue() as? String }.getOrNull() } ?: return@launch
                val page = current(ed)
                if (page.blocks.getOrNull(index)?.src != block.src) return@launch
                page.setPicture(index, src = src)
                changedLater(page)
            } finally {
                withContext(NonCancellable + Dispatchers.IO) { scratch.deleteRecursively() }
            }
        }
    }

    /**
     * INSERT > Audio: a finished recording becomes a file on page [ed], then leaves the cache.
     * Back while recording ends it as the page closes: it is still kept, on the page it was made on.
     * A recording the page couldn't take stays in the cache rather than being lost.
     */
    fun attachRecording(file: File, ed: PageEditor) {
        viewModelScope.launch {
            if (editor === ed) flushSave()
            val asset = io { it.run("page.attach", mapOf("path" to ed.doc.path, "source" to file.absolutePath)) }
            val src = asset?.let { runCatching { org.json.JSONTokener(it).nextValue() as? String }.getOrNull() }
            if (src == null) {
                message = "The recording could not be added to the page."
                return@launch
            }
            withContext(Dispatchers.IO) { file.delete() }
            val page = current(ed)
            page.insertFile(file.name, src)
            changedLater(page)
        }
    }

    /** The editor of [ed]'s page now: the page may have been left and opened again meanwhile. */
    private fun current(ed: PageEditor): PageEditor = editor?.takeIf { it.doc.path == ed.doc.path } ?: ed

    /**
     * A change made to page [ed] after a wait (a file copied in, pages drawn): saved as any edit
     * while the page is still open, and at once when it was left in the meantime.
     */
    private suspend fun changedLater(ed: PageEditor) {
        if (editor === ed) edited() else saveNow(ed)
    }

    /** A folder of its own in the cache for one task's files; the task makes it and removes it when done. */
    private fun scratchDir(app: Context, kind: String): File = File(app.cacheDir, "$kind-${java.util.UUID.randomUUID()}")

    private fun displayName(context: Context, uri: Uri): String? = runCatching {
        context.contentResolver.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
            if (c.moveToFirst()) c.getString(0) else null
        }
    }.getOrNull()

    /** More > Send: the page's words, to any app that takes text. */
    fun pageAsText(): String {
        val ed = editor ?: return ""
        return buildString {
            if (ed.title.isNotBlank()) appendLine(ed.title).appendLine()
            for (b in ed.blocks) {
                val line = PageEditor.visible(b)
                when (b.kind) {
                    "item" -> appendLine("  ".repeat(b.depth) + (if (b.task != null) (if (b.task) "[x] " else "[ ] ") else if (b.ordered) "${b.number}. " else "• ") + line)
                    "code", "math" -> appendLine(b.text)
                    "rule" -> appendLine("---")
                    "image" -> appendLine("[${b.alt.ifBlank { "picture" }}]")
                    "drawing" -> appendLine("[${b.alt.ifBlank { "drawing" }}]")
                    "table" -> (listOf(b.head) + b.rows).forEach { row -> appendLine(row.joinToString("\t") { cell -> cell.joinToString("") { it.text } }) }
                    else -> appendLine(line)
                }
            }
        }.trimEnd()
    }

    // ---- tree changes ----

    fun createNotebook(name: String) = viewModelScope.launch {
        io { it.runForPath("notebook.create", mapOf("name" to name)) }?.let { path ->
            reloadTree()
            if (path.isNotEmpty()) selectNotebook(path)
        }
    }

    fun createSection(title: String) = viewModelScope.launch {
        val parent = navFolder ?: navNotebook ?: return@launch
        io { it.runForPath("node.create", mapOf("parent" to parent, "kind" to "section", "title" to title)) }?.let { path ->
            reloadTree()
            if (path.isNotEmpty()) {
                selectSection(path)
                // A new section starts with a page to write on, ready to open.
                io { it.runForPath("node.create", mapOf("parent" to path, "kind" to "page")) }
                reloadTree()
            }
        }
    }

    fun createGroup(title: String) = viewModelScope.launch {
        val parent = navFolder ?: navNotebook ?: return@launch
        io { it.runForPath("node.create", mapOf("parent" to parent, "kind" to "section-group", "title" to title)) }
        reloadTree()
    }

    /**
     * + Page: a new page in the open section; in Recent Pages, in the default section, or else the
     * newest page's. Back from a page made in Recent Pages goes back there.
     */
    fun createPage() = viewModelScope.launch {
        val fromRecentPages = navSection == null
        // In a section, the page goes there; from Recent Pages, to the default section.
        val section = navSection ?: defaultSection?.takeIf { node(it)?.isSection == true }
            ?: recent.firstNotNullOfOrNull { sectionOf(it)?.path } ?: tree.firstNotNullOfOrNull { nb -> firstSection(nb)?.path }
        if (section == null) {
            message = "Make a section first, then add pages to it."
            return@launch
        }
        val path = io { it.runForPath("node.create", mapOf("parent" to section, "kind" to "page")) } ?: return@launch
        reloadTree()
        if (path.isNotEmpty()) openPage(path, fromRecent = fromRecentPages)
    }

    fun rename(path: String, title: String) = viewModelScope.launch {
        selection = null
        // The open page goes with it only once its changes are written; else nothing moves.
        if (!flushSave() && holdsOpenPage(path)) return@launch
        // One at a time with the page saves and title writes (saveLock), so no save is still
        // writing into the folder as it is renamed, and none reads the old path afterwards.
        saveLock.withLock {
            // The open page itself, when this renames it: its heading and the words the next
            // save checks against are settled below, as writeTitle settles them.
            val open = editor?.takeIf { it.doc.path == path }
            val was = open?.savedTitle?.trim()
            val before = open?.expectedBody
            // Renaming renames the folder too (issue #1093); follow where it went
            // before the tree is read again, or what is kept under it looks gone.
            val moved = io { it.runForPath("node.title", mapOf("path" to path, "title" to title)) } ?: return@withLock
            adoptRenamed(path, moved)
            // The open page renamed here shows its new title, not the one it had, so a later
            // title write does not rename it (and its folder) back. An empty answer is an
            // engine that did not say where it went; the page is then still at [path].
            if (open != null && open.doc.path == moved.ifEmpty { path }) {
                open.title = title.trim()
                open.savedTitle = title.trim()
                open.doc = open.doc.copy(title = title.trim(), hasTitle = true)
                val now = io { it.openPage(open.doc.path) }?.body
                if (now != null && before != null && now != before && sameButFirstHeading(open.doc.format, before, now)) {
                    retitleFirstHeading(open.blocks, was.orEmpty(), title.trim())
                    open.expectedBody = now
                }
            }
        }
        reloadTree()
    }

    /**
     * A node was renamed on disk (issue #1093): every place kept under its old
     * folder follows it to the new one — the open page (and [also], an editor
     * being written for), the columns, Back, Recent, and what is remembered
     * between runs. Nothing is reopened.
     */
    private fun adoptRenamed(from: String, to: String, also: PageEditor? = null) {
        if (from.isEmpty() || to.isEmpty() || from == to) return
        fun r(path: String) = remappedPath(path, from, to)
        fun rOrNull(path: String?) = path?.let { r(it) }
        for (ed in listOfNotNull(editor, also).distinct()) {
            val path = r(ed.doc.path)
            if (path != ed.doc.path) ed.doc = ed.doc.copy(path = path, dir = rOrNull(ed.doc.dir))
        }
        navNotebook = rOrNull(navNotebook)
        navFolder = rOrNull(navFolder)
        navSection = rOrNull(navSection)
        defaultSection = rOrNull(defaultSection)
        lastPage = rOrNull(lastPage)
        shortcut = rOrNull(shortcut)
        if (recent.any { r(it) != it }) {
            // Kept, but not published to the widget yet: the tree still holds the old paths,
            // so publishing now would drop the renamed page from it. The reload every caller
            // makes after a rename publishes it against the new tree.
            recent = recent.map { r(it) }
            prefs.edit().putString("recent", recent.joinToString("\n")).apply()
        }
        for (i in stack.indices) {
            val screen = stack[i]
            if (screen is Screen.Page) stack[i] = Screen.Page(r(screen.path))
        }
        searchHits = searchHits.map { it.copy(path = r(it.path)) }
        if (selection?.let { r(it.path) != it.path } == true) selection = null
        val edit = prefs.edit()
        for (key in listOf("page", "notebook", "defaultSection", "pendingShortcut")) {
            prefs.getString(key, null)?.let { if (r(it) != it) edit.putString(key, r(it)) }
        }
        // The section last open in a notebook is kept under the notebook's path.
        for ((key, value) in prefs.all) {
            if (!key.startsWith("section:") || value !is String) continue
            val notebook = key.removePrefix("section:")
            if (r(notebook) != notebook || r(value) != value) {
                edit.remove(key)
                edit.putString("section:${r(notebook)}", r(value))
            }
        }
        edit.apply()
    }

    fun recolor(path: String, color: String) = viewModelScope.launch {
        selection = null
        io { it.run("node.color", mapOf("path" to path, "color" to color)) }
        reloadTree()
    }

    /**
     * A row dropped by a drag: the page, section or section group goes just before [before] in
     * [to] ("" for last). The section on show follows it when it stays in the notebook on show.
     */
    fun place(path: String, to: String, before: String) = viewModelScope.launch {
        selection = null
        // The open page goes with it only once its changes are written; else nothing moves.
        if (!flushSave() && holdsOpenPage(path)) return@launch
        val shown = navSection == path
        val moved = io { it.runForPath("node.place", mapOf("path" to path, "to" to to, "before" to before)) } ?: return@launch
        if (editor?.doc?.path == path && moved != path) editor = null
        reloadTree()
        if (shown && moved.isNotEmpty() && node(moved)?.isSection == true && notebookOf(moved)?.path == navNotebook) navSection = moved
    }

    fun moveUp(path: String, up: Boolean) = viewModelScope.launch {
        io { it.run(if (up) "node.move_up" else "node.move_down", mapOf("path" to path)) }
        reloadTree()
        selection = node(path)
    }

    /** Whether the open page is the node at [path] or inside it. */
    private fun holdsOpenPage(path: String): Boolean = editor?.doc?.path?.let { it == path || it.startsWith(path.trimEnd('/') + "/") } == true

    /** Pages, sections and groups go to their notebook's recycle bin; a notebook is put away. */
    fun delete(node: TreeNode) = viewModelScope.launch {
        selection = null
        val open = editor?.takeIf { node.isPage && it.doc.path == node.path }
        // Its waiting save is held back while it goes, so the page isn't written as it goes.
        if (open != null) {
            saveJob?.cancel()
            inkJob?.cancel()
        }
        val done = if (node.isNotebook) io { it.run("notebook.close", mapOf("path" to node.path)) } else io { it.run("node.delete", mapOf("path" to node.path)) }
        if (open != null && editor === open) {
            if (done != null) {
                editor = null
                if (stack.last() is Screen.Page) stack.removeAt(stack.lastIndex)
            } else {
                // Not deleted: the page stays open, and what was waiting is saved after all.
                if (open.dirty) edited()
                if (open.ink?.dirty == true) inkEdited()
            }
        }
        reloadTree()
    }

    /**
     * Copy/Move page: into [to], a section, put last there. An open page's changes are written
     * first (nothing is copied or moved when they can't be); a moved open page is closed.
     */
    fun copyOrMove(node: TreeNode, to: String, move: Boolean) = viewModelScope.launch {
        selection = null
        val open = editor?.takeIf { it.doc.path == node.path }
        if (open != null) {
            if (!flushSave()) return@launch
            renameIfChanged(open)
            if (move) {
                editor = null
                if (stack.last() is Screen.Page) stack.removeAt(stack.lastIndex)
            }
        }
        io { it.run(if (move) "node.move" else "node.copy", mapOf("path" to node.path, "to" to to)) }
        reloadTree()
    }

    fun addWelcome(format: String, thenHelp: Boolean = false) = viewModelScope.launch {
        // Not added: nothing else is chosen in its place (the engine says why).
        val path = io { it.installWelcome(format) } ?: return@launch
        reloadTree()
        // Only the notebook just added is chosen, its path as given or as the phone resolves it.
        val notebooks = tree
        val nb = notebooks.firstOrNull { it.path == path } ?: withContext(Dispatchers.IO) {
            val wanted = canonical(path) ?: return@withContext null
            notebooks.firstOrNull { canonical(it.path) == wanted }
        }
        nb?.let { selectNotebook(it.path) }
        if (thenHelp) openHelp()
    }

    /**
     * Help and Support: the Welcome notebook's how-to pages, in the phone's language when it has
     * them (else English). False when the Welcome notebook isn't in the list.
     */
    fun openHelp(): Boolean {
        // A language tag says `he` for Hebrew, where Locale.language still says `iw`.
        val section = helpSection(tree, java.util.Locale.getDefault().toLanguageTag()) ?: return false
        openNode(section)
        return true
    }

    fun setDefault(section: TreeNode) {
        selection = null
        defaultSection = section.path
        prefs.edit().putString("defaultSection", section.path).apply()
    }

    /**
     * Whether the notebooks, the default section and the settings are read. Until then a
     * shortcut, link or quick note is held, and carried out once they are.
     */
    private var ready = false

    /** A home-screen shortcut's page or section, held until the notebooks are read. */
    private var shortcut: String? = null

    /** Opens what a home-screen shortcut names: a page, or a section's list of pages. */
    fun openFromShortcut(path: String) {
        if (ready) {
            openNode(path)
        } else {
            shortcut = path
            keepPending()
        }
    }

    /** An app-icon shortcut's new note, held until the notebooks are read. */
    private var pendingQuick: QuickNote? = null

    /** What the quick note just opened starts with, and the editor of the page it is for. */
    private var quickStartOn by mutableStateOf<Pair<PageEditor, QuickNote>?>(null)

    /**
     * What the quick note just opened starts with, for its page to carry out once it shows. Only
     * that page's editor sees it: another page open meanwhile doesn't carry it out.
     */
    var quickStart: QuickNote?
        get() = quickStartOn?.takeIf { it.first === editor }?.second
        set(value) {
            quickStartOn = value?.let { kind -> editor?.let { it to kind } }
        }

    /** An app-icon shortcut: a new page in the default section, opened and ready for [kind]. */
    fun quickNote(kind: QuickNote) {
        if (ready) {
            viewModelScope.launch { makeQuickNote(kind) }
        } else {
            pendingQuick = kind
            keepPending()
        }
    }

    /**
     * Keeps the requests held until the notebooks are read with the settings, so a process the
     * system stops meanwhile takes them up again when its window comes back ([resumePending]).
     */
    private fun keepPending() {
        val edit = prefs.edit()
        if (shortcut != null) edit.putString("pendingShortcut", shortcut) else edit.remove("pendingShortcut")
        if (pendingLink != null) edit.putString("pendingLink", pendingLink) else edit.remove("pendingLink")
        if (pendingQuick != null) edit.putString("pendingQuick", pendingQuick?.name) else edit.remove("pendingQuick")
        edit.apply()
    }

    /**
     * The window came back after the system stopped the app: a shortcut, link or quick note it
     * hadn't carried out yet is held again. One carried out already is no longer kept, so it
     * isn't done twice (a second page, a second photo).
     */
    fun resumePending() {
        if (ready) return
        shortcut = shortcut ?: prefs.getString("pendingShortcut", null)
        pendingLink = pendingLink ?: prefs.getString("pendingLink", null)
        pendingQuick = pendingQuick ?: prefs.getString("pendingQuick", null)?.let { name -> QuickNote.entries.firstOrNull { it.name == name } }
    }

    private suspend fun makeQuickNote(kind: QuickNote) {
        // Quick notes land in the default section, as from Recent Pages.
        val section = defaultSection?.takeIf { node(it)?.isSection == true }
            ?: recent.firstNotNullOfOrNull { sectionOf(it)?.path } ?: tree.firstNotNullOfOrNull { nb -> firstSection(nb)?.path }
        if (section == null) {
            message = "Make a section first, then add pages to it."
            return
        }
        val path = io { it.runForPath("node.create", mapOf("parent" to section, "kind" to "page")) }?.takeIf { it.isNotEmpty() } ?: return
        reloadTree()
        if (stack.last() !is Screen.Page) showNav()
        openPage(path, fromRecent = true).join()
        // Only once the new page is open, and for its editor alone.
        if (editor?.doc?.path == path) quickStart = kind
    }

    /** A `notecraft:` link tapped in another app, held until the notebooks are read. */
    private var pendingLink: String? = null

    /** Opens what a `notecraft:` link names (Send > Link writes them). */
    fun openFromLink(link: String) {
        if (ready) {
            viewModelScope.launch { followLink(link) }
        } else {
            pendingLink = link
            keepPending()
        }
    }

    private suspend fun followLink(link: String) {
        val path = io { it.followLink(link) }
        if (path == null) message = "That page isn't in the notebooks on this phone." else openNode(path)
    }

    /** Send > Link: the open page's link, or "" when it has none. */
    suspend fun pageLink(): String {
        val path = editor?.doc?.path ?: return ""
        return io { it.linkTo(path) }.orEmpty()
    }

    /** Open Link: where a link on the open page leads, or null when no page is open. */
    suspend fun resolveLink(href: String): LinkTarget? {
        val page = editor?.doc?.path ?: return null
        return io { it.resolveLink(page, href) }
    }

    /**
     * Open Link to a notebook, section group, section or page: a page opens, a section shows its
     * pages, a notebook or group its sections.
     */
    fun openLinked(path: String) = openNode(path)

    private fun openNode(path: String) {
        val n = node(path)
        when {
            n == null -> message = "That page or section is no longer there."
            n.isPage -> openPage(path, fromRecent = false)
            n.isSection -> {
                showNav()
                notebookOf(path)?.let { selectNotebook(it.path) }
                navFolder = parentOf(path)?.path ?: navNotebook
                selectSection(path)
            }
            n.isNotebook -> {
                showNav()
                selectNotebook(path)
            }
            n.isGroup -> {
                showNav()
                notebookOf(path)?.let { selectNotebook(it.path) }
                selectFolder(n)
            }
            else -> message = "That can't be opened here."
        }
    }

    /** A diagram drawn in [paletteJson]'s colours at [scale] pixels a point; null when the engine can't. */
    suspend fun diagram(source: String, paletteJson: String, scale: Float): android.graphics.Bitmap? {
        val png = io { it.diagramPng(source, paletteJson, scale) } ?: return null
        return withContext(Dispatchers.IO) { runCatching { android.graphics.BitmapFactory.decodeByteArray(png, 0, png.size) }.getOrNull() }
    }

    /**
     * A drawing's picture ([src], an SVG in the page's folder [pageDir]) at [scale] pixels a
     * point; null when it isn't in that folder or can't be drawn.
     */
    suspend fun drawing(pageDir: String, src: String, scale: Float): android.graphics.Bitmap? {
        val file = withContext(Dispatchers.IO) { pageFile(pageDir, src) } ?: return null
        val png = io { it.drawingPng(file.path, scale) } ?: return null
        return withContext(Dispatchers.IO) { runCatching { android.graphics.BitmapFactory.decodeByteArray(png, 0, png.size) }.getOrNull() }
    }

    /** An equation typeset to draw, [size] pixels to the em; null when the engine can't. */
    suspend fun mathLayout(tex: String, size: Float, display: Boolean): com.alientechsoftware.notecraft.engine.MathLayout? =
        io { it.mathLayout(tex, size, display) }

    /** Organize: files the open page into section [to] and keeps it open there. */
    fun organize(to: String) = viewModelScope.launch {
        val ed = editor ?: return@launch
        if (sectionOf(ed.doc.path)?.path == to) return@launch
        // Filed only once its changes are written.
        if (!flushSave()) return@launch
        renameIfChanged(ed)
        val moved = io { it.runForPath("node.move", mapOf("path" to ed.doc.path, "to" to to)) } ?: return@launch
        editor = null
        reloadTree()
        if (moved.isNotEmpty()) openPage(moved, fromRecent)
    }

    // ---- search ----

    /** Counts the searches asked for: only the latest one's hits are shown. */
    private var searchGeneration = 0

    fun search(query: String) {
        searchQuery = query
        // A newer search, or the field cleared, drops what an older one is still looking for.
        val generation = ++searchGeneration
        if (query.isBlank()) {
            searchHits = emptyList()
            return
        }
        viewModelScope.launch {
            val hits = io { it.search(query) } ?: emptyList()
            if (generation == searchGeneration) searchHits = hits
        }
    }

    companion object {
        private const val TAG = "NoteCraft"

        /** Stands for "no ink file now" in a save's answer; an SVG's text never starts so. */
        private const val NO_INK_FILE = "\u0000no ink file"

        /** The largest file the store puts on a page (512 MiB). */
        private const val MAX_ATTACHMENT_BYTES = 512L * 1024 * 1024
    }
}

/** The lists a narrow phone shows one at a time. */
enum class NarrowList { Notebooks, Recent, Sections, Pages }

/**
 * Copies [input] to [output], no more than [limit] bytes: true when all of it fit, false when
 * there was more (the rest isn't read).
 */
internal fun copyAtMost(input: InputStream, output: OutputStream, limit: Long): Boolean {
    val buffer = ByteArray(64 * 1024)
    var total = 0L
    while (true) {
        val n = input.read(buffer)
        if (n < 0) return true
        total += n
        if (total > limit) return false
        output.write(buffer, 0, n)
    }
}

/**
 * [path] with the folder [from] renamed to [to] (#1093), when it is that folder or inside
 * it; [path] itself otherwise. A sibling whose name merely starts alike (`section-2` beside
 * `section`) is not inside it and does not move.
 */
internal fun remappedPath(path: String, from: String, to: String): String {
    val old = from.trimEnd('/')
    return when {
        old.isEmpty() || to.isEmpty() -> path
        path == old -> to
        path.startsWith("$old/") -> to.trimEnd('/') + path.removePrefix(old)
        else -> path
    }
}

/**
 * Whether page words [a] and [b] (a page's body in [format]) differ only inside the first
 * heading, as a rename leaves them: the first `<h1>` of an HTML page, or the first `# ` line of
 * a Markdown one.
 */
internal fun sameButFirstHeading(format: String, a: String, b: String): Boolean {
    fun around(s: String): Pair<String, String>? = if (format == "cmgfm") {
        val lines = s.split('\n')
        val i = lines.indexOfFirst { it.startsWith("# ") }
        if (i < 0) null else lines.take(i).joinToString("\n") to lines.drop(i + 1).joinToString("\n")
    } else {
        val start = s.indexOf("<h1>")
        val end = if (start < 0) -1 else s.indexOf("</h1>", start + 4)
        if (end < 0) null else s.substring(0, start + 4) to s.substring(end)
    }
    val outside = around(a) ?: return false
    return outside == around(b)
}

/**
 * Renames the first top-level heading among [blocks] from [was] to [now], as renaming the page
 * renames it on disk; false (nothing changed) when it doesn't say [was].
 */
internal fun retitleFirstHeading(blocks: MutableList<Block>, was: String, now: String): Boolean {
    val at = blocks.indexOfFirst { it.kind == "heading" && it.level == 1 }
    if (at < 0 || blocks[at].plainText.trim() != was.trim()) return false
    blocks[at] = blocks[at].copy(spans = listOf(Span(now)))
    return true
}

/**
 * Where Help and Support leads: the first section of the Welcome notebook's group for the
 * language of [languageTag] (groups are named like `10-en`), else the English one. Null when
 * the Welcome notebook isn't among [notebooks].
 */
internal fun helpSection(notebooks: List<com.alientechsoftware.notecraft.engine.TreeNode>, languageTag: String): String? {
    val welcome = notebooks.firstOrNull { it.isNotebook && it.path.substringAfterLast('/').startsWith("welcome-to-notecraft") } ?: return null
    val language = languageTag.substringBefore('-').lowercase()
    val groups = welcome.children.filter { it.isGroup }
    fun named(code: String) = groups.firstOrNull { it.path.substringAfterLast('/').substringAfter('-') == code }
    val group = named(language) ?: named("en")
    return (group?.children?.firstOrNull { it.isSection } ?: welcome.children.firstOrNull { it.isSection })?.path
}

/**
 * Draws each page of the PDF [src] (a path in [pageDir]) as a picture in [scratch], in order:
 * white, twice its size in points as the desktop app makes them (less for a page over 4096
 * pixels). Empty, with nothing left behind, when it can't be read.
 */
internal fun drawPrintout(pageDir: File, src: String, scratch: File): List<File> {
    val root = pageDir.canonicalFile
    val file = File(root, src).canonicalFile
    if (!file.path.startsWith(root.path + File.separator) || !file.isFile) return emptyList()
    scratch.deleteRecursively()
    scratch.mkdirs()
    val made = mutableListOf<File>()
    try {
        android.os.ParcelFileDescriptor.open(file, android.os.ParcelFileDescriptor.MODE_READ_ONLY).use { fd ->
            val pdf = android.graphics.pdf.PdfRenderer(fd)
            try {
                for (i in 0 until pdf.pageCount) {
                    val page = pdf.openPage(i)
                    try {
                        val scale = minOf(2f, 4096f / maxOf(page.width, page.height, 1))
                        val bitmap = android.graphics.Bitmap.createBitmap(
                            (page.width * scale).toInt().coerceAtLeast(1),
                            (page.height * scale).toInt().coerceAtLeast(1),
                            android.graphics.Bitmap.Config.ARGB_8888,
                        )
                        try {
                            bitmap.eraseColor(android.graphics.Color.WHITE)
                            page.render(bitmap, null, null, android.graphics.pdf.PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                            val out = File(scratch, "page-${(i + 1).toString().padStart(3, '0')}.png")
                            made += out
                            // A picture that couldn't be encoded fails the whole printout.
                            val written = out.outputStream().use { bitmap.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, it) }
                            if (!written) throw java.io.IOException("page ${i + 1} could not be encoded")
                        } finally {
                            bitmap.recycle()
                        }
                    } finally {
                        page.close()
                    }
                }
            } finally {
                pdf.close()
            }
        }
    } catch (e: Exception) {
        // A locked or broken file: nothing half drawn is kept.
        made.forEach { it.delete() }
        Log.w("NoteCraft", "printout of $src failed", e)
        return emptyList()
    }
    return made
}

/**
 * The picture [src] of the page folder [pageDir], turned a quarter clockwise, written into
 * [scratch] under its own name (PNG stays PNG, anything else becomes JPEG); null when it isn't in
 * the page's folder or can't be read or written. Very large pictures are scaled to 4096 pixels on
 * the long side.
 */
internal fun turnPicture(pageDir: File, src: String, scratch: File): File? {
    val root = pageDir.canonicalFile
    val file = File(root, src).canonicalFile
    if (!file.path.startsWith(root.path + File.separator) || !file.isFile) return null
    val bounds = android.graphics.BitmapFactory.Options().apply { inJustDecodeBounds = true }
    android.graphics.BitmapFactory.decodeFile(file.path, bounds)
    if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
    var sample = 1
    while (bounds.outWidth / sample > 4096 || bounds.outHeight / sample > 4096) sample *= 2
    val bitmap = android.graphics.BitmapFactory.decodeFile(file.path, android.graphics.BitmapFactory.Options().apply { inSampleSize = sample }) ?: return null
    val matrix = android.graphics.Matrix().apply { postRotate(90f) }
    val turned = android.graphics.Bitmap.createBitmap(bitmap, 0, 0, bitmap.width, bitmap.height, matrix, true)
    if (turned !== bitmap) bitmap.recycle()
    val png = file.extension.equals("png", ignoreCase = true)
    val out = File(scratch, file.nameWithoutExtension + if (png) ".png" else ".jpg")
    val written = try {
        scratch.mkdirs()
        out.outputStream().use { turned.compress(if (png) android.graphics.Bitmap.CompressFormat.PNG else android.graphics.Bitmap.CompressFormat.JPEG, 92, it) }
    } finally {
        turned.recycle()
    }
    // Not encoded: no half-written picture takes the old one's place.
    if (!written) {
        out.delete()
        return null
    }
    return out
}

/** The extensions a page shows as a picture, as notecraft_store::assets::media_kind has them. */
internal val PICTURE_EXTENSIONS = setOf("png", "jpg", "jpeg", "gif", "webp", "bmp", "svg", "jxl")

/**
 * The extension a dropped item is kept under when it is a picture the page can show, else null.
 * [type] is the item's own type; [described] the drag's types, for an item whose source names none.
 */
internal fun droppedPictureExtension(type: String?, described: List<String>): String? {
    val subtype = (type ?: described.singleOrNull())?.lowercase()?.takeIf { it.startsWith("image/") }?.removePrefix("image/") ?: return null
    return if (subtype == "svg+xml") "svg" else subtype.takeIf { it in PICTURE_EXTENSIONS }
}
