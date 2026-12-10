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
import com.alientechsoftware.notecraft.engine.Nib
import com.alientechsoftware.notecraft.engine.NoteCraftEngine
import com.alientechsoftware.notecraft.engine.SearchHit
import com.alientechsoftware.notecraft.engine.TreeNode
import java.io.File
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
                // The app opens on what a shortcut named, or else on the page it was left on.
                val asked = shortcut
                shortcut = null
                val linked = pendingLink
                pendingLink = null
                val quick = pendingQuick
                pendingQuick = null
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
        io { it.tree() }?.let { tree = it }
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
    fun notebookOf(path: String): TreeNode? = tree.firstOrNull { it.find(path) != null }

    /** The section a page is in, and the folders above it. */
    fun parentOf(path: String): TreeNode? {
        fun walk(n: TreeNode): TreeNode? = n.children.firstNotNullOfOrNull { c -> if (c.path == path) n else walk(c) }
        return tree.firstNotNullOfOrNull { walk(it) }
    }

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

    /** Folders in the notebooks folder that are not open: notebooks that were put away. */
    /** The notebooks in the notebooks folder that aren't open; none when the folder can't be read. */
    fun closedNotebooks(): List<String> = runCatching {
        val folder = notebooksFolder.takeIf { it.isNotBlank() } ?: return emptyList()
        val open = tree.mapNotNull { canonical(it.path) }.toSet()
        File(folder).listFiles().orEmpty()
            .filter { it.isDirectory && !it.name.startsWith(".") && canonical(it.path) !in open }
            .map { it.path }
            .sorted()
    }.getOrDefault(emptyList())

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
        navSection = firstSection(group)?.path ?: navSection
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
        this@AppViewModel.fromRecent = fromRecent
        // Back from the page, a narrow phone shows the list it came from.
        narrowList = if (fromRecent) NarrowList.Recent else NarrowList.Pages
        lastPage = path
        prefs.edit().putString("page", path).putBoolean("pageFromRecent", fromRecent).apply()
        flushSave()
        val doc = io { it.openPage(path) } ?: return@launch
        val look = io { it.run("page.paper", mapOf("path" to path)) }?.let(::parseLook) ?: ("none" to null)
        val justify = io { it.run("page.justify", mapOf("path" to path)) }?.let(::jsonText).orEmpty()
        val columns = io { it.run("page.columns", mapOf("path" to path)) }?.let(::jsonText).orEmpty()
        val ink = io { it.openInk(path) }
        editor = PageEditor(doc).also {
            it.paper = look.first
            it.pageColor = look.second
            it.loadJustify(justify)
            it.loadColumns(columns)
            it.ink = ink?.let { page -> InkLayer(page, doc.editable) }
        }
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
            saveNow(ed)
            renameIfChanged(ed)
            if (editor === ed) editor = null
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

    suspend fun flushSave() {
        saveJob?.cancel()
        inkJob?.cancel()
        editor?.let { ed ->
            ed.ink?.let { saveInk(ed, it) }
            saveNow(ed)
        }
    }

    /** A stroke the pen just finished: settled by the engine, then put on the page. */
    fun addStroke(raw: com.alientechsoftware.notecraft.engine.InkStroke, live: Any) {
        val layer = editor?.ink ?: return
        viewModelScope.launch {
            val done = io { it.finishStroke(raw) } ?: raw
            layer.add(done)
            // The plain line goes when its finished stroke is there, unless a new one began.
            layer.endLive(live)
            inkEdited()
        }
    }

    /** Called after every change to the ink: saves it a moment after the last one. */
    fun inkEdited() {
        val ed = editor ?: return
        val layer = ed.ink ?: return
        inkJob?.cancel()
        inkJob = viewModelScope.launch {
            delay(500)
            // Once begun, a save finishes: stopped half way, the file would be written but not
            // known to be, and the next save would take it for someone else's change.
            withContext(NonCancellable) { saveInk(ed, layer) }
        }
    }

    /** Writes the ink beside the page, then has the page's words name it, or stop naming it. */
    private suspend fun saveInk(ed: PageEditor, layer: InkLayer) = inkLock.withLock {
        if (!layer.dirty || !layer.canDraw) return@withLock
        val revision = layer.revision
        val strokes = layer.strokes.toList()
        val written = io { it.saveInk(ed.doc.path, strokes, layer.savedText) ?: NO_INK_FILE } ?: return@withLock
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
        editor?.let { renameIfChanged(it) }
    }

    /**
     * Writes what changed on the page. One save at a time, and once begun it finishes: a save
     * stopped half way (by the next keystroke, or by leaving the page) would have written the
     * page without knowing it had, and every later save would take the page for someone else's
     * change and be refused.
     */
    private suspend fun saveNow(ed: PageEditor) = withContext(NonCancellable) { saveLock.withLock { writePage(ed) } }

    private suspend fun writePage(ed: PageEditor) {
        if (!ed.editable || !ed.dirty) return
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
        val written = io { it.savePage(ed.doc, expected, blocks, boxes, newColumns, newJustify) } ?: return
        ed.expectedBody = written
        ed.savedRevision = revision
        ed.lastJustify = justify
        ed.lastColumns = columns
    }

    /** Writes the page's title when it changed; true when it did. Like [saveNow], it finishes once begun. */
    private suspend fun renameIfChanged(ed: PageEditor): Boolean = withContext(NonCancellable) { saveLock.withLock { writeTitle(ed) } }

    private suspend fun writeTitle(ed: PageEditor): Boolean {
        val wanted = ed.title.trim()
        if (wanted == ed.savedTitle.trim() || !ed.editable) return false
        io { it.run("node.title", mapOf("path" to ed.doc.path, "title" to wanted)) } ?: return false
        ed.savedTitle = wanted
        // Renaming can change a heading in the body that matched the old title: the next save
        // checks against the text as it is now. Only when nothing is waiting to be saved.
        if (!ed.dirty) io { it.openPage(ed.doc.path) }?.let { ed.expectedBody = it.body }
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
            val temp = File(app.cacheDir, name.replace(Regex("[\\\\/:*?\"<>|]"), "_"))
            val copied = withContext(Dispatchers.IO) {
                runCatching { app.contentResolver.openInputStream(uri)?.use { input -> temp.outputStream().use { input.copyTo(it) } } != null }.getOrDefault(false)
            }
            if (!copied) {
                message = if (picture) "That picture could not be read." else "That file could not be read."
                return@launch
            }
            val asset = io { it.run("page.attach", mapOf("path" to ed.doc.path, "source" to temp.absolutePath)) }
            withContext(Dispatchers.IO) { temp.delete() }
            val src = asset?.let { runCatching { org.json.JSONTokener(it).nextValue() as? String }.getOrNull() } ?: return@launch
            if (picture) {
                ed.insertImage(src, name.substringBeforeLast('.'))
            } else {
                val at = ed.insertFile(name, src)
                // A file whose pages the phone can draw: kept as it is, or printed out too.
                if (ed.blocks[at].fileCard?.printable == true && editor === ed) insertAs = at
            }
            changedLater(ed)
        }
    }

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
            val scratch = File(app.cacheDir, "printout")
            val drawn = withContext(Dispatchers.IO) { runCatching { drawPrintout(File(ed.doc.path), card.src, scratch) }.getOrDefault(emptyList()) }
            val links = if (drawn.isEmpty()) null else io { it.storePrintout(ed.doc.path, card.src, drawn.map { f -> f.absolutePath }) }
            withContext(Dispatchers.IO) { scratch.deleteRecursively() }
            val pages = links?.size ?: 0
            if (pages <= 0) {
                message = "That file could not be printed out."
                return@launch
            }
            // The page may have changed while the pages were drawn: the card is looked for again.
            val at = if (ed.blocks.getOrNull(index)?.fileCard?.src == card.src) index else ed.blocks.indexOfFirst { it.fileCard?.src == card.src }
            if (at < 0) return@launch
            ed.addPrintout(at, pages)
            changedLater(ed)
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
            val turned = withContext(Dispatchers.IO) { runCatching { turnPicture(File(ed.doc.path), block.src, File(app.cacheDir, "turn")) }.getOrNull() }
            if (turned == null) {
                message = "That picture could not be turned."
                return@launch
            }
            val asset = io { it.run("page.attach", mapOf("path" to ed.doc.path, "source" to turned.absolutePath)) }
            withContext(Dispatchers.IO) { turned.delete() }
            val src = asset?.let { runCatching { org.json.JSONTokener(it).nextValue() as? String }.getOrNull() } ?: return@launch
            if (ed.blocks.getOrNull(index)?.src != block.src) return@launch
            ed.setPicture(index, src = src)
            changedLater(ed)
        }
    }

    /**
     * INSERT > Audio: a finished recording becomes a file on page [ed], then leaves the cache.
     * Back while recording ends it as the page closes: it is still kept, on the page it was made on.
     */
    fun attachRecording(file: File, ed: PageEditor) {
        viewModelScope.launch {
            if (editor === ed) flushSave()
            val asset = io { it.run("page.attach", mapOf("path" to ed.doc.path, "source" to file.absolutePath)) }
            withContext(Dispatchers.IO) { file.delete() }
            val src = asset?.let { runCatching { org.json.JSONTokener(it).nextValue() as? String }.getOrNull() }
            if (src == null) {
                message = "The recording could not be added to the page."
                return@launch
            }
            ed.insertFile(file.name, src)
            changedLater(ed)
        }
    }

    /**
     * A change made to page [ed] after a wait (a file copied in, pages drawn): saved as any edit
     * while the page is still open, and at once when it was left in the meantime.
     */
    private suspend fun changedLater(ed: PageEditor) {
        if (editor === ed) edited() else saveNow(ed)
    }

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
        io { it.run("node.title", mapOf("path" to path, "title" to title)) }
        reloadTree()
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
        flushSave()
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

    /** Pages, sections and groups go to their notebook's recycle bin; a notebook is put away. */
    fun delete(node: TreeNode) = viewModelScope.launch {
        selection = null
        if (node.isPage && editor?.doc?.path == node.path) {
            saveJob?.cancel()
            editor = null
            if (stack.last() is Screen.Page) stack.removeAt(stack.lastIndex)
        }
        if (node.isNotebook) io { it.run("notebook.close", mapOf("path" to node.path)) } else io { it.run("node.delete", mapOf("path" to node.path)) }
        reloadTree()
    }

    /** Copy/Move page: into [to], a section, put last there. A moved open page is closed first. */
    fun copyOrMove(node: TreeNode, to: String, move: Boolean) = viewModelScope.launch {
        selection = null
        if (move && editor?.doc?.path == node.path) {
            flushSave()
            editor?.let { renameIfChanged(it) }
            editor = null
            if (stack.last() is Screen.Page) stack.removeAt(stack.lastIndex)
        }
        io { it.run(if (move) "node.move" else "node.copy", mapOf("path" to node.path, "to" to to)) }
        reloadTree()
    }

    fun addWelcome(format: String, thenHelp: Boolean = false) = viewModelScope.launch {
        val path = io { it.installWelcome(format) }
        reloadTree()
        val nb = path?.let { p -> tree.firstOrNull { it.path == p } } ?: tree.lastOrNull()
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

    /** A home-screen shortcut's page or section, held until the notebooks are read. */
    private var shortcut: String? = null

    /** Opens what a home-screen shortcut names: a page, or a section's list of pages. */
    fun openFromShortcut(path: String) {
        if (engine == null) shortcut = path else openNode(path)
    }

    /** An app-icon shortcut's new note, held until the notebooks are read. */
    private var pendingQuick: QuickNote? = null

    /** What the quick note just opened starts with, for its page to carry out once it shows. */
    var quickStart by mutableStateOf<QuickNote?>(null)

    /** An app-icon shortcut: a new page in the default section, opened and ready for [kind]. */
    fun quickNote(kind: QuickNote) {
        if (engine == null) pendingQuick = kind else viewModelScope.launch { makeQuickNote(kind) }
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
        quickStart = kind
    }

    /** A `notecraft:` link tapped in another app, held until the notebooks are read. */
    private var pendingLink: String? = null

    /** Opens what a `notecraft:` link names (Send > Link writes them). */
    fun openFromLink(link: String) {
        if (engine == null) pendingLink = link else viewModelScope.launch { followLink(link) }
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

    /** Open Link to a notebook, section or page: a page opens, a section shows its pages. */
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
        flushSave()
        renameIfChanged(ed)
        val moved = io { it.runForPath("node.move", mapOf("path" to ed.doc.path, "to" to to)) } ?: return@launch
        editor = null
        reloadTree()
        if (moved.isNotEmpty()) openPage(moved, fromRecent)
    }

    // ---- search ----

    fun search(query: String) {
        searchQuery = query
        viewModelScope.launch {
            searchHits = if (query.isBlank()) emptyList() else io { it.search(query) } ?: emptyList()
        }
    }

    companion object {
        private const val TAG = "NoteCraft"

        /** Stands for "no ink file now" in a save's answer; an SVG's text never starts so. */
        private const val NO_INK_FILE = "\u0000no ink file"
    }
}

/** The lists a narrow phone shows one at a time. */
enum class NarrowList { Notebooks, Recent, Sections, Pages }

/**
 * The picture [src] of the page folder [pageDir], turned a quarter clockwise, written into
 * [scratch] under its own name (PNG stays PNG, anything else becomes JPEG); null when it isn't in
 * the page's folder or can't be read. Very large pictures are scaled to 4096 pixels on the long side.
 */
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
                        bitmap.eraseColor(android.graphics.Color.WHITE)
                        page.render(bitmap, null, null, android.graphics.pdf.PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                        val out = File(scratch, "page-${(i + 1).toString().padStart(3, '0')}.png")
                        made += out
                        out.outputStream().use { bitmap.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, it) }
                        bitmap.recycle()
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
    scratch.mkdirs()
    val out = File(scratch, file.nameWithoutExtension + if (png) ".png" else ".jpg")
    out.outputStream().use { turned.compress(if (png) android.graphics.Bitmap.CompressFormat.PNG else android.graphics.Bitmap.CompressFormat.JPEG, 92, it) }
    turned.recycle()
    return out
}
