package com.alientechsoftware.notecraft.ui

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.BitmapFactory
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.draganddrop.dragAndDropTarget
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.InlineTextContent
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.appendInlineContent
import androidx.compose.foundation.text.selection.LocalTextSelectionColors
import androidx.compose.foundation.text.selection.TextSelectionColors
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draganddrop.DragAndDropEvent
import androidx.compose.ui.draganddrop.DragAndDropTarget
import androidx.compose.ui.draganddrop.toAndroidDragEvent
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.Placeholder
import androidx.compose.ui.text.PlaceholderVerticalAlign
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.OffsetMapping
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.input.TransformedText
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.BaselineShift
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import com.alientechsoftware.notecraft.engine.Block
import com.alientechsoftware.notecraft.engine.CellSpan
import com.alientechsoftware.notecraft.engine.FileCard
import com.alientechsoftware.notecraft.engine.Span
import com.alientechsoftware.notecraft.engine.SpanEdit
import com.alientechsoftware.notecraft.engine.TableLook
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** A point of type on the page, in sp: 11 pt body text is 16 sp, as the phone apps draw it. */
private const val SP_PER_PT = 16f / 11f

private val TABS = listOf("Home", "Insert", "Draw", "View")

/**
 * What another app drags onto the page: a screenshot's preview, a picture in a browser or a
 * gallery. Every drag is taken, so dropping what the page cannot take in yet is said.
 */
private fun pictureDrop(context: android.content.Context, vm: AppViewModel) = object : DragAndDropTarget {
    override fun onDrop(event: DragAndDropEvent): Boolean {
        val drag = event.toAndroidDragEvent()
        val clip = drag.clipData ?: return false
        val described = clip.description?.let { d -> (0 until d.mimeTypeCount).map(d::getMimeType) }.orEmpty()
        // The right to read the items lasts until it is released, once they are copied.
        val permissions = (context as? android.app.Activity)?.requestDragAndDropPermissions(drag)
        vm.dropPictures((0 until clip.itemCount).map { clip.getItemAt(it).uri }, described) { permissions?.release() }
        return true
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
fun PageScreen(vm: AppViewModel, ed: PageEditor) {
    val c = LocalChrome.current
    val context = LocalContext.current
    var tab by rememberSaveable { mutableIntStateOf(0) }
    var zoom by remember(ed) { mutableFloatStateOf(1f) }
    var linkDialog by remember { mutableStateOf(false) }
    var editLink by remember { mutableStateOf<PageEditor.LinkRun?>(null) }
    var altText by remember { mutableStateOf<Int?>(null) }
    // DRAW: the picked pen's place on the rack, ERASER, or null while typing.
    var drawTool by remember(ed) { mutableStateOf<Int?>(null) }
    // Putting the lasso down lets go of what it chose.
    LaunchedEffect(ed, drawTool) { if (drawTool != LASSO) ed.ink?.clearChosen() }
    val focus = LocalFocusManager.current
    var deleteDialog by remember { mutableStateOf(false) }
    var organizeDialog by remember { mutableStateOf(false) }
    var sendDialog by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    BackHandler(enabled = ed.find != null) { ed.find = null }
    val pickPicture = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri -> uri?.let { vm.attach(it, picture = true) } }
    val pickFile = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri -> uri?.let { vm.attach(it, picture = false) } }
    // A photo taken for a quick note goes to the cache first, where the camera app may write it.
    // Where it goes and the page it is for are kept together, through the app being closed and
    // made again while the camera is open.
    var photo by rememberSaveable { mutableStateOf<Pair<String, String>?>(null) }
    val takePhoto = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { taken ->
        val pending = photo
        photo = null
        if (taken && pending != null) {
            if (pending.second == ed.doc.path) vm.attach(android.net.Uri.parse(pending.first), picture = true) else vm.message = "The photo was taken for another page."
        }
    }
    val recorder = remember { Recorder(context.applicationContext) }
    var recordingSince by remember { mutableStateOf<Long?>(null) }
    val startRecording = {
        if (recorder.start()) recordingSince = System.currentTimeMillis() else vm.message = "The microphone could not be opened."
    }
    // One way to end a recording, whatever ends it; once it has ended, it does nothing.
    val stopRecording: () -> Unit = {
        recordingSince = null
        recorder.stop()?.let { vm.attachRecording(it, ed) }
    }
    val askMic = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) startRecording() else vm.message = "Recording needs the microphone. It can be allowed in the phone's settings."
    }
    // Leaving the page, or the app, ends a recording and keeps what was said: the app sent to the
    // background stops it as well, though the page stays open behind.
    DisposableEffect(ed) { onDispose { if (recorder.recording) stopRecording() } }
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { if (recorder.recording) stopRecording() }
    val title = if (vm.fromRecent) "Recent Pages" else vm.sectionOf(ed.doc.path)?.title.orEmpty()
    val narrow = isNarrow()
    // Narrow phones: the pen in the bar starts drawing with the tool used last.
    var narrowTool by rememberSaveable { mutableIntStateOf(1) }
    // Read so Undo and Redo follow every change. While drawing they take back ink.
    ed.revision
    val inkSteps = ed.ink?.takeIf { if (narrow) drawTool != null else tab == 2 }
    inkSteps?.revision
    val canUndo = inkSteps?.canUndo() ?: ed.canUndo()
    val canRedo = inkSteps?.canRedo() ?: ed.canRedo()
    val undo = { if (inkSteps != null) { inkSteps.undo(); vm.inkEdited() } else { ed.undo(); vm.edited() } }
    val redo = { if (inkSteps != null) { inkSteps.redo(); vm.inkEdited() } else { ed.redo(); vm.edited() } }
    val onPicture = { pickPicture.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }
    val onAudio = {
        when {
            recordingSince != null -> stopRecording()
            ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED -> startRecording()
            else -> askMic.launch(Manifest.permission.RECORD_AUDIO)
        }
    }
    val onFile = { pickFile.launch(arrayOf("*/*")) }
    // Voice: the phone's own speech prompt; what it heard goes in at the caret.
    val dictate = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { r ->
        val said = r.data?.getStringArrayListExtra(android.speech.RecognizerIntent.EXTRA_RESULTS)?.firstOrNull()
        if (r.resultCode == android.app.Activity.RESULT_OK && !said.isNullOrBlank()) {
            ed.insertDictated(said)
            vm.edited()
        }
    }
    val onVoice = {
        val listen = android.content.Intent(android.speech.RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
            .putExtra(android.speech.RecognizerIntent.EXTRA_LANGUAGE_MODEL, android.speech.RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
        if (runCatching { dictate.launch(listen) }.isFailure) vm.message = "This phone has no speech recognition to dictate with."
    }
    // A quick note from the app icon starts with what it was for: words, a to-do, a photo or a recording.
    LaunchedEffect(ed, vm.quickStart) {
        val start = vm.quickStart ?: return@LaunchedEffect
        vm.quickStart = null
        if (!ed.editable) return@LaunchedEffect
        when (start) {
            QuickNote.Note -> ed.startBody(task = false)
            QuickNote.ToDo -> {
                ed.startBody(task = true)
                vm.edited()
            }
            QuickNote.Photo -> {
                ed.startBody(task = false)
                val uri = runCatching {
                    val file = File(File(context.cacheDir, "photo").apply { mkdirs() }, "photo-${System.currentTimeMillis()}.jpg")
                    androidx.core.content.FileProvider.getUriForFile(context, "${context.packageName}.files", file)
                }.getOrNull()
                // No camera app: a picture from the gallery instead.
                val launched = uri != null && runCatching { photo = uri.toString() to ed.doc.path; takePhoto.launch(uri) }.isSuccess
                if (!launched) onPicture()
            }
            QuickNote.Audio -> {
                ed.startBody(task = false)
                onAudio()
            }
        }
    }
    val pageMenu = listOf(
        "Organize" to { organizeDialog = true },
        "Send" to { sendDialog = true },
        "Find on Page" to {
            drawTool = null
            ed.findAt = 0
            ed.find = ""
        },
        "Delete page" to { deleteDialog = true },
        "Add to Home screen" to {
            val page = vm.node(ed.doc.path)
            if (page == null || !pinToHome(context, page)) vm.message = "This home screen does not take shortcuts."
        },
        "Zoom in" to { zoom = (zoom * 1.25f).coerceAtMost(3f) },
        "Zoom out" to { zoom = (zoom / 1.25f).coerceAtLeast(0.5f) },
        "Settings" to { vm.open(Screen.Settings) },
    )
    val drop = remember(vm, context) { pictureDrop(context, vm) }
    Column(Modifier.fillMaxSize().background(c.ribbon).dragAndDropTarget(shouldStartDragAndDrop = { true }, target = drop)) {
        if (ed.find != null) {
            FindBar(ed) { ed.find = null }
            if (!narrow) RibbonTabs(TABS, tab) { tab = it }
        } else if (narrow) {
            // A plain bar: back to the list, then Search (Undo and Redo while typing or
            // drawing), the pen, and More, which also holds Undo and Redo.
            TopBar("", navIcon = NoteIcons.Arrow, navLabel = "Back", onNav = vm::showNav) {
                val drawing = drawTool != null
                if (drawing || ed.caretIn || ed.cellIn) {
                    BarIcon(NoteIcons.Undo, "Undo", enabled = canUndo, onClick = undo)
                    BarIcon(NoteIcons.Redo, "Redo", enabled = canRedo, onClick = redo)
                } else {
                    BarIcon(NoteIcons.Search, "Search") { vm.open(Screen.Search) }
                }
                // The pen shows the tool it draws with: the one in use, or the one used last.
                val shown = drawTool ?: narrowTool
                val icon = when {
                    shown == ERASER -> NoteIcons.Eraser
                    shown == LASSO -> NoteIcons.Lasso
                    InkLayer.RACK.getOrNull(shown)?.tool == "highlighter" -> NoteIcons.MarkerTip
                    else -> NoteIcons.PenTip
                }
                PenButton(drawing, icon, enabled = ed.ink?.canDraw == true) {
                    if (drawing) {
                        drawTool = null
                    } else {
                        drawTool = narrowTool
                        focus.clearFocus()
                    }
                }
                BarMenu(listOf("Undo" to undo, "Redo" to redo) + pageMenu) { label ->
                    when (label) {
                        "Undo" -> canUndo
                        "Redo" -> canRedo
                        else -> true
                    }
                }
            }
        } else {
            TopBar(title, navIcon = NoteIcons.Menu, navLabel = "Navigation", onNav = vm::showNav) {
                BarIcon(NoteIcons.Search, "Search") { vm.open(Screen.Search) }
                BarIcon(NoteIcons.Undo, "Undo", enabled = canUndo, onClick = undo)
                BarIcon(NoteIcons.Redo, "Redo", enabled = canRedo, onClick = redo)
                // The wide layout's menu has no Find on Page: Search on the bar does that job.
                BarMenu(pageMenu.filter { it.first != "Find on Page" })
            }
            RibbonTabs(TABS, tab) {
                tab = it
                if (it != 2) drawTool = null
            }
        }
        if (!narrow) {
            when (tab) {
                0 -> HomeRibbon(vm, ed)
                1 -> InsertRibbon(vm, ed, recording = recordingSince != null, onPicture = onPicture, onAudio = onAudio, onFile = onFile, onLink = { linkDialog = true })
                2 -> DrawRibbon(ed, drawTool, onNib = vm::setNib) {
                    drawTool = it
                    // A pen down puts the keyboard away: the page is drawn on, not typed in.
                    if (it != null) focus.clearFocus()
                }
                else -> ViewRibbon(vm, ed, zoom) { zoom = it }
            }
        }
        recordingSince?.let { since -> RecordingBar(since, onStop = stopRecording) }
        if (!ed.editable) ReadOnlyNote(ed)
        Column(Modifier.weight(1f).imePadding()) {
            Box(Modifier.weight(1f)) {
                // selected words get the page's own card menu
                PageTextMenu(Modifier.fillMaxSize(), suppressed = ed.linkBar != null || ed.pictureBar != null) {
                    // Selected words are shaded grey, with handles in the accent; a tapped link
                    // shows its bar and no caret handle.
                    val selection = TextSelectionColors(
                        handleColor = if (ed.linkBar != null) Color.Transparent else c.accent,
                        backgroundColor = if (c.dark) Color(0xFF6C6A68) else Color(0xFFC6C6C6),
                    )
                    CompositionLocalProvider(LocalTextSelectionColors provides selection) {
                        // Each page gets its own lines: one opened from a link must not take
                        // over the last page's caret, selection or scroll.
                        key(ed) {
                            PageCanvas(vm, ed, zoom, onZoom = { zoom = it }, tool = drawTool, modifier = Modifier.fillMaxSize())
                        }
                    }
                }
                // In the light theme the ribbon, or a narrow phone's bar, casts a soft shadow onto the page.
                if (!c.dark) {
                    val (deep, alpha) = if (narrow) 6.dp to 0x1E else 2.5.dp to 0x14
                    Box(Modifier.fillMaxWidth().height(deep).background(Brush.verticalGradient(listOf(Color(alpha shl 24), Color.Transparent))))
                }
                val tool = drawTool
                if (narrow && tool != null) {
                    DrawCard(tool, Modifier.fillMaxWidth()) {
                        drawTool = it
                        if (it != ERASER) narrowTool = it
                    }
                }
            }
            if (narrow && (ed.caretIn || ed.cellIn) && ed.editable && drawTool == null) {
                CommandRow(vm, ed, recording = recordingSince != null, onPicture = onPicture, onVoice = onVoice, onAudio = onAudio, onFile = onFile, onLink = { linkDialog = true })
            }
        }
    }
    if (linkDialog) LinkDialog(ed.selectedText(), onDone = { text, address -> ed.setLink(text, address); vm.edited() }) { linkDialog = false }
    editLink?.let { run ->
        LinkDialog(run.text, run.address, onDone = { text, address -> ed.setLink(run.block, run.start, run.end, text, address); vm.edited() }) { editLink = null }
    }
    ed.linkBar?.let { bar -> LinkBarMenu(vm, ed, bar, onEdit = { editLink = it }) }
    ed.pictureBar?.let { bar -> PictureBarMenu(vm, ed, bar, onAltText = { altText = it }) }
    altText?.let { at ->
        val picture = ed.blocks.getOrNull(at)
        val file = picture?.fileCard
        if (picture?.kind == "image") {
            AltTextDialog(picture.alt, onDone = { ed.setPicture(at, alt = it); vm.edited() }) { altText = null }
        } else if (file != null) {
            AltTextDialog(file.alt, onDone = { ed.setFileAlt(at, it); vm.edited() }) { altText = null }
        } else {
            altText = null
        }
    }
    ed.openFileAsk?.let { src ->
        val name = ed.blocks.firstNotNullOfOrNull { it.fileCard?.takeIf { card -> card.src == src }?.name } ?: src.substringAfterLast('/')
        // The page's scope, not the dialog's: the file is still being found when the dialog goes.
        OpenFileDialog(name, onOpen = { scope.launch { openLink(context, vm, src) } }) { ed.openFileAsk = null }
    }
    // A PDF just put in: kept as a file, or printed out as well.
    vm.insertAs?.let { at ->
        ListDialog(
            title = "Insert file as",
            options = listOf("Attachment", "Printout"),
            onPick = { choice ->
                vm.insertAs = null
                if (choice == "Printout") vm.printOut(at)
            },
            onDismiss = { vm.insertAs = null },
        )
    }
    BackHandler(enabled = ed.pictureBar != null) { ed.pictureBar = null }
    // Back puts a tapped link's bar away, the caret after the link.
    BackHandler(enabled = ed.linkBar != null) {
        ed.linkBar?.let { it.select(TextRange(it.run.end)) }
        ed.linkBar = null
    }
    LaunchedEffect(ed.openRequest) {
        val href = ed.openRequest ?: return@LaunchedEffect
        // Clearing the request restarts this effect: the open goes on in the page's scope.
        ed.openRequest = null
        scope.launch { openLink(context, vm, href) }
    }
    if (organizeDialog) {
        val page = vm.node(ed.doc.path)
        if (page == null) {
            organizeDialog = false
        } else {
            val section = vm.sectionOf(page.path)
            val place = listOfNotNull(vm.notebookOf(page.path)?.title, section?.title).joinToString(" >> ")
            CopyMoveDialog(vm.tree, page, onDone = { to, _ -> vm.organize(to) }, onDismiss = { organizeDialog = false }, organize = true, place = place, section = section?.path)
        }
    }
    if (sendDialog) {
        ListDialog("Send as", listOf("PDF", "Plain Text", "Link"), onPick = { scope.launch { sendPage(context, vm, ed, it) } }) { sendDialog = false }
    }
    if (deleteDialog) {
        AppDialog("Delete page?", onDismiss = { deleteDialog = false }, confirm = "Delete", onConfirm = {
            deleteDialog = false
            vm.node(ed.doc.path)?.let(vm::delete)
        }) {
            Text("The page goes to the notebook's recycle bin.", color = c.navText)
        }
    }
}

/**
 * Send as PDF, Plain Text or Link: the page handed to an app the person picks. The PDF is drawn
 * off the main thread into a folder of its own in the cache's send folder (older ones are cleared
 * a day later).
 */
private suspend fun sendPage(context: android.content.Context, vm: AppViewModel, ed: PageEditor, how: String) {
    val title = ed.title.ifBlank { "Untitled page" }
    fun share(send: Intent) {
        send.putExtra(Intent.EXTRA_SUBJECT, title)
        runCatching { context.startActivity(Intent.createChooser(send, null)) }
    }
    when (how) {
        "PDF" -> {
            val date = ed.dateBlock().takeIf { it >= 0 }?.let { ed.blocks[it].plainText.trim() }
            val blocks = ed.blocks.toList()
            // Drawings are SVG: the engine draws their pictures first, at the PDF's sharpness.
            val pixelsPerPoint = context.resources.displayMetrics.density
            val drawings = blocks.filter { it.kind == "drawing" }.map { it.svg }.distinct()
                .mapNotNull { svg -> vm.drawing(ed.doc.path, svg, pixelsPerPoint)?.let { svg to it.asImageBitmap() } }.toMap()
            val config = context.resources.configuration
            // Equations laid out as the page view lays them out (MathBlock), at the screen's pixels.
            val mathSize = PagePdf.MATH_SIZE * config.fontScale * pixelsPerPoint
            val maths = blocks.filter { it.kind == "math" }.map { it.text }.distinct()
                .mapNotNull { tex -> vm.mathLayout(tex, mathSize, display = true)?.let { tex to it } }.toMap()
            val page = PagePdf.Page(ed.title, date, blocks, ed.ink?.strokes?.toList().orEmpty(), ed.paper, ed.pageColor, ed.doc.path, ed.editable, drawings, maths)
            val width = ed.pageWidth.takeIf { it > 0f } ?: config.screenWidthDp.toFloat()
            val made = withContext(Dispatchers.Default) {
                runCatching {
                    // The app's cache on the shared storage, where it can be copied off over USB. Each
                    // PDF has a folder of its own, so one shared before stays there for the app it went to.
                    val send = File(context.externalCacheDir ?: context.cacheDir, "send")
                    PagePdf.clearStale(send, System.currentTimeMillis())
                    val folder = File(send, System.currentTimeMillis().toString()).apply { mkdirs() }
                    File(folder, PagePdf.fileName(ed.title)).also {
                        PagePdf.write(context, page, width, config.fontScale, context.resources.displayMetrics.density, it)
                    }
                }.onFailure { android.util.Log.w("NoteCraft", "Send as PDF", it) }
            }
            val file = made.getOrNull()
            if (file == null) {
                vm.message = if (made.exceptionOrNull() is PagePdf.TooLong) {
                    "This page is too long for one PDF: it would take more than ${PagePdf.MAX_SHEETS} sheets."
                } else {
                    "The PDF could not be made."
                }
                return
            }
            val uri = androidx.core.content.FileProvider.getUriForFile(context, "${context.packageName}.files", file)
            val send = Intent(Intent.ACTION_SEND).setType("application/pdf")
                .putExtra(Intent.EXTRA_STREAM, uri)
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            send.clipData = android.content.ClipData.newRawUri(file.name, uri)
            share(send)
        }
        "Link" -> {
            val link = vm.pageLink()
            if (link.isEmpty()) vm.message = "This page has no link." else share(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, link))
        }
        else -> share(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, vm.pageAsText()))
    }
}

/** While INSERT > Audio records: a red dot, the time so far, and Stop. */
@Composable
private fun RecordingBar(since: Long, onStop: () -> Unit) {
    val c = LocalChrome.current
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(since) {
        while (true) {
            now = System.currentTimeMillis()
            kotlinx.coroutines.delay(500)
        }
    }
    val seconds = ((now - since) / 1000).coerceAtLeast(0)
    Row(
        Modifier.fillMaxWidth().height(44.dp).background(c.menuSelected).padding(start = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(10.dp).background(Color(0xFFE81123), CircleShape))
        Spacer(Modifier.width(10.dp))
        Text("Recording  %d:%02d".format(seconds / 60, seconds % 60), color = c.navText, fontSize = 15.sp, modifier = Modifier.weight(1f))
        Box(
            Modifier.fillMaxHeight().clickable(role = Role.Button, onClick = onStop).padding(horizontal = 16.dp),
            contentAlignment = Alignment.Center,
        ) {
            Text("STOP", color = c.accent, fontSize = 14.sp, fontWeight = FontWeight.Medium)
        }
    }
}

@Composable
private fun ReadOnlyNote(ed: PageEditor) {
    val c = LocalChrome.current
    val why = if (ed.doc.readOnly) "This page is locked read only." else "This page uses things the phone cannot edit yet, so it opens read only here."
    Text(why, color = c.muted, fontSize = 13.sp, modifier = Modifier.fillMaxWidth().background(c.menuSelected).padding(horizontal = 16.dp, vertical = 8.dp))
}

/** The open page as it stands, beside the search results; it can still be scrolled and typed in. */
@Composable
fun PagePreview(vm: AppViewModel, ed: PageEditor, modifier: Modifier) {
    var zoom by remember { mutableFloatStateOf(1f) }
    PageCanvas(vm, ed, zoom, onZoom = { zoom = it }, tool = null, modifier = modifier)
}

/** The page: its colour and paper, the title over its rule, the date, and the box of text. */
@Composable
private fun PageCanvas(vm: AppViewModel, ed: PageEditor, zoom: Float, onZoom: (Float) -> Unit, tool: Int?, modifier: Modifier) {
    val c = LocalChrome.current
    val bg = NoteColors.pageTint(ed.pageColor, c.dark, c.page)
    val density = LocalDensity.current
    val zoomNow by rememberUpdatedState(zoom)
    val zoomTo by rememberUpdatedState(onZoom)
    val scroll = rememberScrollState()
    val paths = remember(ed) { InkPaths() }
    val nib = tool?.let { InkLayer.RACK.getOrNull(it) }
    BoxWithConstraints(
        modifier.background(bg).pointerInput(Unit) {
            // Two fingers zoom and move the page; one finger scrolls and places the caret, or
            // draws while a pen is picked.
            awaitEachGesture {
                awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
                var current = zoomNow
                do {
                    val event = awaitPointerEvent(PointerEventPass.Initial)
                    if (event.changes.count { it.pressed } >= 2) {
                        val z = event.calculateZoom()
                        if (z != 1f) {
                            current = (current * z).coerceIn(0.5f, 3f)
                            zoomTo(current)
                        }
                        val pan = event.calculatePan()
                        if (pan.y != 0f) scroll.dispatchRawDelta(-pan.y)
                        event.changes.forEach { it.consume() }
                    }
                } while (event.changes.any { it.pressed })
            }
        },
    ) {
        val viewport = maxHeight
        // Send > PDF lays the page out as wide as it is here at its own size.
        ed.pageWidth = maxWidth.value
        // Where the page's top corner is in the window as it scrolls, for the lasso's card.
        var origin by remember { mutableStateOf(Offset.Zero) }
        CompositionLocalProvider(LocalDensity provides Density(density.density * zoom, density.fontScale)) {
            Column(
                Modifier.fillMaxWidth().verticalScroll(scroll).heightIn(min = viewport / zoom).paper(ed.paper, c)
                    .inkUnder(ed.ink, paths, c.dark)
                    .inkInput(ed.ink, tool, onStroke = vm::addStroke, onErased = vm::inkEdited)
                    .inkOver(ed.ink, paths, c.dark, nib, c.accent)
                    .onGloballyPositioned { origin = it.positionInWindow() },
            ) {
                PageHeader(ed, onEdit = vm::edited)
                Spacer(Modifier.height(36.dp))
                TextBox(vm, ed)
                // Below the text: a tap there writes at the end of the page.
                Box(
                    Modifier.fillMaxWidth().heightIn(min = 240.dp).clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                        enabled = ed.editable,
                    ) {
                        val last = ed.blocks.indexOfLast { it.isText }
                        val target = if (last > ed.dateBlock() && ed.blocks[last].plainText.isEmpty()) last else ed.appendParagraph()
                        ed.pendingFocus = target to ed.blocks[target].plainText.length
                        vm.edited()
                    },
                )
            }
            // Strokes the lasso chose: a card over them, as over chosen words, to delete them
            // (they are moved by dragging them). Gone while they are being dragged.
            val layer = ed.ink
            if (tool == LASSO && layer != null && layer.chosen.isNotEmpty() && layer.dragging == Offset.Zero) {
                val box = layer.chosenBounds()
                if (box != null) {
                    val d = LocalDensity.current.density
                    MenuBar(
                        androidx.compose.ui.geometry.Rect(origin + box.topLeft * d, origin + box.bottomRight * d),
                        listOf("Delete" to { if (layer.deleteChosen()) vm.inkEdited() }),
                    )
                }
            }
        }
    }
}

/** Rule or grid lines across the page, at the desktop app's spacings. */
private fun Modifier.paper(paper: String, c: Chrome): Modifier {
    val step = when (paper) {
        "narrow" -> 16f
        "college" -> 20f
        "standard", "grid-large", "craft-lines", "craft-grid" -> 24f
        "wide", "grid-huge" -> 32f
        "grid-small" -> 12f
        "grid-medium" -> 18f
        else -> return this
    }
    val grid = paper.startsWith("grid") || paper == "craft-grid"
    val craft = paper.startsWith("craft")
    return drawBehind {
        val gap = step.dp.toPx()
        val thin = 1.dp.toPx()
        var i = 1
        var y = gap
        while (y < size.height) {
            drawLine(c.paperLine, Offset(0f, y), Offset(size.width, y), strokeWidth = if (craft && i % 5 == 0) thin * 2 else thin)
            y += gap
            i++
        }
        if (grid) {
            var j = 1
            var x = gap
            while (x < size.width) {
                drawLine(c.paperLine, Offset(x, 0f), Offset(x, size.height), strokeWidth = if (craft && j % 5 == 0) thin * 2 else thin)
                x += gap
                j++
            }
        }
    }
}

/** The title on its rule, and under it the date and time the page was made. */
@Composable
private fun PageHeader(ed: PageEditor, onEdit: () -> Unit) {
    val c = LocalChrome.current
    val dateIndex = ed.dateBlock()
    Column(Modifier.padding(start = 42.dp, top = 50.dp, end = 12.dp).widthIn(max = 336.dp).fillMaxWidth()) {
        BasicTextField(
            value = ed.title,
            onValueChange = {
                ed.title = it.replace("\n", " ")
                onEdit()
            },
            readOnly = !ed.editable,
            singleLine = true,
            textStyle = TextStyle(fontSize = 28.sp, fontWeight = FontWeight.Light, color = c.pageText),
            cursorBrush = SolidColor(c.accent),
            keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = ImeAction.Next),
            keyboardActions = KeyboardActions(onNext = {
                val first = ed.blocks.indices.firstOrNull { it != dateIndex && ed.blocks[it].isText }
                ed.pendingFocus = (first ?: ed.appendParagraph()) to 0
            }),
            modifier = Modifier.fillMaxWidth().padding(start = 15.dp, end = 4.dp, bottom = 2.dp).onFocusChanged {
                if (it.isFocused) {
                    ed.caretIn = false
                    ed.focused = -1
                }
            },
        )
        Box(Modifier.fillMaxWidth().height(1.dp).background(c.rule))
        if (dateIndex >= 0) {
            val line = ed.blocks[dateIndex].plainText.trim()
            val cut = line.lastIndexOf(", ")
            Row(Modifier.padding(start = 15.dp, top = 5.dp)) {
                Text(if (cut > 0) line.substring(0, cut) else line, color = c.dateText, fontSize = 14.sp, modifier = Modifier.width(208.dp))
                if (cut > 0) Text(line.substring(cut + 2), color = c.dateText, fontSize = 14.sp)
            }
        }
    }
}

/**
 * The page's text in its box. While the caret is in it, the box shows its edge and a bar with
 * a grip, as boxes on a page do.
 */
@Composable
private fun TextBox(vm: AppViewModel, ed: PageEditor) {
    val c = LocalChrome.current
    val editing = (ed.caretIn || ed.cellIn) && ed.editable
    val dateIndex = ed.dateBlock()
    // Find on Page: the matches line by line, and the one the bar is on.
    ed.revision
    val hits = ed.findHits()
    val current = hits.getOrNull(ed.findAt.coerceIn(0, (hits.size - 1).coerceAtLeast(0)))
    val byBlock = hits.groupBy { it.block }
    Column(
        Modifier.padding(start = 33.dp, end = 10.dp).fillMaxWidth()
            .then(if (editing) Modifier.border(1.dp, c.boxBar) else Modifier),
    ) {
        Box(Modifier.fillMaxWidth().height(12.dp).background(if (editing) c.boxBar else Color.Transparent), contentAlignment = Alignment.Center) {
            if (editing) {
                Row(horizontalArrangement = Arrangement.spacedBy(3.dp)) {
                    repeat(4) { Box(Modifier.size(3.dp).background(c.muted, CircleShape)) }
                }
            }
        }
        Column(Modifier.padding(start = 23.dp, end = 8.dp, bottom = 10.dp)) {
            ed.blocks.forEachIndexed { i, block ->
                // The page naming its ink is drawn over the page, not shown as a line.
                if (i != dateIndex && !block.isInk) {
                    key(i) { BlockView(vm, ed, i, block, byBlock[i].orEmpty(), current?.takeIf { it.block == i }) }
                }
            }
        }
    }
}

@Composable
private fun blockStyle(block: Block): TextStyle = textStyleOf(block, LocalChrome.current)

/** How a line of the page is set: its style's size and face, its colour and its alignment. Shared with Send > PDF. */
internal fun textStyleOf(block: Block, c: Chrome): TextStyle {
    val id = when (block.kind) {
        "heading" -> "h${block.level.coerceIn(1, 6)}"
        "quote" -> "quote"
        else -> "normal"
    }
    val look = headingLook(id, c)
    return TextStyle(
        fontSize = look.size.sp,
        lineHeight = (look.size * 1.3125f).sp,
        fontWeight = look.weight,
        fontStyle = look.style,
        fontFamily = look.family,
        color = look.colour ?: c.pageText,
        // Every line keeps its full height, a line on its own as well as in a run.
        lineHeightStyle = LineHeightStyle(LineHeightStyle.Alignment.Center, LineHeightStyle.Trim.None),
        textAlign = when (block.mark) {
            "center" -> TextAlign.Center
            "right" -> TextAlign.Right
            "left" -> TextAlign.Left
            else -> TextAlign.Start
        },
    )
}

@Composable
private fun BlockView(vm: AppViewModel, ed: PageEditor, index: Int, block: Block, found: List<FindHit> = emptyList(), current: FindHit? = null) {
    val c = LocalChrome.current
    val topGap = if (block.kind == "heading") 8.dp else 0.dp
    Box(Modifier.padding(top = topGap)) {
        when (block.kind) {
            "heading", "paragraph", "item", "quote" -> {
                val card = block.fileCard
                if (card != null) FileBlock(ed, index, card) else TextBlock(vm, ed, index, block, found.map { it.range }, current?.range)
            }
            "code" -> CodeBlock(vm, ed, index, block)
            "math" -> MathBlock(vm, block.text)
            "rule" -> Box(Modifier.padding(vertical = 10.dp).fillMaxWidth().height(1.dp).background(c.rule))
            "table" -> when {
                TableEdit.tooLargeToShow(block) -> LargeTable(block)
                ed.editable -> EditableTable(vm, ed, index, block, found, current)
                else -> TableBlock(block, found, current)
            }
            "drawing" -> DrawingBlock(vm, ed, block)
            "image" -> ImageBlock(vm, ed, index, block)
        }
    }
}

/**
 * A display equation, drawn as the desktop draws it (KaTeX's layout in the KaTeX faces), centred
 * and scrolled sideways when wider than the page. One the engine can't lay out shows its TeX.
 */
@Composable
private fun MathBlock(vm: AppViewModel, tex: String) {
    val c = LocalChrome.current
    // A display equation is set a fifth larger than the page's words, as KaTeX sets it.
    val size = with(LocalDensity.current) { 18.sp.toPx() }
    val typeset by produceState<Pair<Boolean, com.alientechsoftware.notecraft.engine.MathLayout?>>(false to null, tex, size) {
        value = true to vm.mathLayout(tex, size, display = true)
    }
    val (done, layout) = typeset
    when {
        layout != null -> Box(Modifier.fillMaxWidth().padding(vertical = 6.dp).horizontalScroll(rememberScrollState()), contentAlignment = Alignment.Center) {
            MathFormula(layout, c.pageText, tex)
        }
        done -> ReadOnlyCode(tex, "maths (TeX)")
        else -> Spacer(Modifier.height(24.dp))
    }
}

/**
 * A drawing made of ink on the desktop: its picture, at its own size or smaller to fit the page.
 * Its strokes can't be changed here; the block is saved back as it came.
 */
@Composable
private fun DrawingBlock(vm: AppViewModel, ed: PageEditor, block: Block) {
    val c = LocalChrome.current
    val scale = LocalDensity.current.density
    val picture by produceState<Pair<Boolean, android.graphics.Bitmap?>>(false to null, ed.doc.path, block.svg, scale) {
        value = true to vm.drawing(ed.doc.path, block.svg, scale)
    }
    val (done, bitmap) = picture
    BoxWithConstraints(Modifier.fillMaxWidth().padding(vertical = 4.dp)) {
        when {
            bitmap != null -> {
                val (w, h) = with(LocalDensity.current) { bitmap.width.toDp() to bitmap.height.toDp() }
                val fit = if (w > maxWidth) maxWidth / w else 1f
                Image(bitmap.asImageBitmap(), contentDescription = block.alt.ifBlank { "Drawing" }, modifier = Modifier.size(w * fit, h * fit))
            }
            done -> Text(if (block.alt.isNotBlank()) "[drawing: ${block.alt}]" else "[drawing]", color = c.muted, fontSize = 14.sp)
            else -> Spacer(Modifier.height(24.dp))
        }
    }
}

/** Whether a line has maths written in it (inline TeX), drawn as formulas while it is read. */
private val Block.hasInlineMath get() = spans.any { it.math && it.text.isNotBlank() }

/**
 * A line with inline maths, as read: its words as styled, each formula set in the KaTeX faces in
 * its place (as its TeX while it is being set, or if it can't be). A formula stands in for its
 * own TeX, so the line's characters are its own and [onTap] gets the place tapped in the line.
 */
@Composable
private fun MathLine(vm: AppViewModel, spans: List<Span>, style: TextStyle, found: Found, modifier: Modifier, anywhere: Boolean, onTap: (Int) -> Unit) {
    val c = LocalChrome.current
    val density = LocalDensity.current
    val size = with(density) { style.fontSize.takeIf { it.isSp }?.toPx() ?: 16.sp.toPx() }
    val texes = remember(spans) { spans.filter { it.math && it.text.isNotBlank() }.map { it.text }.distinct() }
    val layouts by produceState(emptyMap<String, com.alientechsoftware.notecraft.engine.MathLayout>(), texes, size) {
        value = texes.mapNotNull { tex -> vm.mathLayout(tex, size, display = false)?.let { tex to it } }.toMap()
    }
    val text = remember(spans, layouts, c.dark, found) {
        buildAnnotatedString {
            for (s in spans) {
                if (s.math && s.text in layouts) appendInlineContent("math:${s.text}", s.text) else append(annotate(listOf(s), c.dark))
            }
            found.shade(this)
        }
    }
    // A formula sits on the words' middle: its box is centred on its maths axis (a quarter of an
    // em above its baseline), so the baseline lands on the line's.
    val axis = size * 0.25f
    val inline = remember(layouts, density, c.pageText) {
        layouts.mapKeys { "math:${it.key}" }.mapValues { (key, layout) ->
            val half = maxOf(layout.ascent - axis, layout.descent + axis)
            with(density) {
                InlineTextContent(Placeholder(layout.width.toSp(), (half * 2).toSp(), PlaceholderVerticalAlign.TextCenter)) {
                    Box(Modifier.fillMaxSize()) {
                        MathFormula(layout, c.pageText, key.removePrefix("math:"), Modifier.offset(y = (half - (layout.ascent - axis)).toDp()))
                    }
                }
            }
        }
    }
    val geometry = remember { LineGeometry() }
    val tap by rememberUpdatedState(onTap)
    Text(
        text,
        style = style,
        inlineContent = inline,
        onTextLayout = { geometry.layout = it },
        modifier = modifier.onGloballyPositioned { geometry.coords = it }.then(
            // While it can be edited, a tap anywhere on the line puts the caret at the nearest
            // place; read only, only a tap on a character counts (a link opens).
            if (anywhere) {
                Modifier.pointerInput(Unit) { detectTapGestures { p -> geometry.layout?.let { tap(it.getOffsetForPosition(p)) } } }
            } else {
                Modifier.glyphTaps(geometry) { tap(it) }
            },
        ),
    )
}

/** The page's colours for a diagram, as the desktop's palette takes them. */
private fun diagramPalette(c: Chrome): String {
    fun hex(colour: Color) = "#%06X".format(0xFFFFFF and colour.toArgb())
    val page = c.page
    return org.json.JSONObject()
        .put("background", hex(page))
        .put("fill", hex(androidx.compose.ui.graphics.lerp(page, c.accent, 0.14f)))
        .put("border", hex(c.accent))
        .put("text", hex(c.pageText))
        .put("line", hex(androidx.compose.ui.graphics.lerp(page, c.pageText, 0.8f)))
        .put("label_background", hex(page))
        .put("cluster_fill", hex(androidx.compose.ui.graphics.lerp(page, c.accent, 0.06f)))
        .put("cluster_border", hex(androidx.compose.ui.graphics.lerp(page, c.accent, 0.45f)))
        .toString()
}

/**
 * A Mermaid diagram drawn as the desktop draws it, in the page's colours, at the screen's own
 * sharpness. False when it can't be drawn (the source is shown instead); nothing shows while
 * it is being drawn.
 */
@Composable
private fun DiagramBlock(vm: AppViewModel, source: String, onTap: (() -> Unit)?): Boolean {
    val c = LocalChrome.current
    val scale = LocalDensity.current.density
    val palette = remember(c) { diagramPalette(c) }
    val drawn by produceState<Pair<Boolean, android.graphics.Bitmap?>>(false to null, source, palette, scale) {
        value = true to vm.diagram(source, palette, scale)
    }
    val (done, bitmap) = drawn
    if (done && bitmap == null) return false
    BoxWithConstraints(Modifier.fillMaxWidth().padding(vertical = 6.dp), contentAlignment = Alignment.Center) {
        if (bitmap == null) {
            Spacer(Modifier.height(48.dp))
        } else {
            // Drawn at its own size, or made smaller to fit the page's width: a wide one (a long
            // sequence, a mind map) is seen whole rather than cut at the edge.
            val (w, h) = with(LocalDensity.current) { bitmap.width.toDp() to bitmap.height.toDp() }
            val fit = if (w > maxWidth) maxWidth / w else 1f
            Image(
                bitmap.asImageBitmap(),
                contentDescription = "Diagram",
                modifier = Modifier.size(w * fit, h * fit)
                    .then(if (onTap != null) Modifier.clickable(role = Role.Button, onClickLabel = "Show the diagram's source", onClick = onTap) else Modifier),
            )
        }
    }
    return true
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun TextBlock(vm: AppViewModel, ed: PageEditor, index: Int, block: Block, found: List<IntRange>, current: IntRange?) {
    val c = LocalChrome.current
    val style = blockStyle(block)
    val line = with(LocalDensity.current) { style.lineHeight.toDp() }
    // The line with the current match scrolls into view.
    val bring = remember { BringIntoViewRequester() }
    LaunchedEffect(current) { if (current != null) runCatching { bring.bringIntoView() } }
    val marks = Found(found, current, c.dark)
    Row(Modifier.bringIntoViewRequester(bring), verticalAlignment = Alignment.Top) {
        if (block.kind == "item") Spacer(Modifier.width(24.dp * block.depth))
        if (block.task != null) {
            TodoCircle(block.task, line, enabled = ed.editable) { ed.toggleTask(index); vm.edited() }
            Spacer(Modifier.width(5.dp))
        }
        block.tag?.let { tag ->
            val (symbol, colour) = tagLook(tag)
            Box(Modifier.width(19.dp).height(line), contentAlignment = Alignment.Center) {
                Text(symbol, color = colour, fontSize = 14.sp, fontWeight = FontWeight.Bold)
            }
            Spacer(Modifier.width(5.dp))
        }
        if (block.kind == "item" && block.task == null) {
            if (block.ordered) {
                Text("${block.number}.", style = style.copy(textAlign = TextAlign.Start), modifier = Modifier.width(19.dp))
            } else {
                Box(Modifier.width(19.dp).height(line), contentAlignment = Alignment.CenterStart) {
                    val dot = Modifier.padding(start = 3.dp).size(6.dp)
                    Box(if (block.depth % 2 == 0) dot.background(style.color, CircleShape) else dot.border(1.dp, style.color, CircleShape))
                }
            }
        }
        if (block.kind == "quote") {
            Box(Modifier.width(3.dp).height(line).background(c.rule))
            Spacer(Modifier.width(10.dp))
        }
        if (ed.editable) {
            EditableLine(vm, ed, index, block, style, marks, Modifier.weight(1f))
        } else if (block.hasInlineMath) {
            MathLine(vm, block.spans, style, marks, Modifier.weight(1f), anywhere = false) { at ->
                ed.linkAt(index, at)?.let { ed.openRequest = it.address }
            }
        } else {
            // A page that can't be edited opens a tapped link at once.
            val geometry = remember { LineGeometry() }
            Text(
                annotate(block.spans, c.dark, marks),
                style = style,
                onTextLayout = { geometry.layout = it },
                modifier = Modifier.weight(1f)
                    .onGloballyPositioned { geometry.coords = it }
                    .glyphTaps(geometry) { at -> ed.linkAt(index, at)?.let { ed.openRequest = it.address } },
            )
        }
    }
}

/** A to-do's round box: empty, or filled with a tick when done. The words are not struck through. */
@Composable
private fun TodoCircle(done: Boolean, line: androidx.compose.ui.unit.Dp, enabled: Boolean, onTick: () -> Unit) {
    val c = LocalChrome.current
    Box(
        Modifier.width(19.dp).height(line).clickable(enabled = enabled, role = Role.Checkbox, onClickLabel = if (done) "Not done" else "Done", onClick = onTick),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            Modifier.size(19.dp).then(if (done) Modifier.background(c.accent, CircleShape) else Modifier.border(1.5.dp, c.muted, CircleShape)),
            contentAlignment = Alignment.Center,
        ) {
            if (done) Icon(NoteIcons.Check, contentDescription = null, tint = Color.White, modifier = Modifier.size(13.dp))
        }
    }
}

@Composable
private fun EditableLine(vm: AppViewModel, ed: PageEditor, index: Int, block: Block, style: TextStyle, found: Found, modifier: Modifier) {
    val c = LocalChrome.current
    val focus = remember { FocusRequester() }
    var value by remember { mutableStateOf(TextFieldValue(block.plainText)) }
    // The block can change from outside the field (undo, a ribbon command, a join): follow it.
    if (value.text != block.plainText) {
        val end = block.plainText.length
        value = TextFieldValue(block.plainText, TextRange(value.selection.start.coerceAtMost(end), value.selection.end.coerceAtMost(end)))
    }
    // A line with maths in it is read with its formulas drawn, and edited as its TeX: it shows
    // the field while it has the caret (or is about to), the drawn line otherwise.
    var editing by remember { mutableStateOf(false) }
    var focused by remember { mutableStateOf(false) }
    LaunchedEffect(ed.pendingFocus) {
        val pending = ed.pendingFocus
        if (pending != null && pending.first == index) {
            val at = pending.second.coerceIn(0, block.plainText.length)
            value = value.copy(selection = TextRange(at))
            // A line drawn with its maths shows its field first, a frame before it can take the caret.
            if (block.hasInlineMath && !editing) {
                editing = true
                withFrameNanos { }
            }
            runCatching { focus.requestFocus() }
            ed.pendingFocus = null
        }
    }
    LaunchedEffect(editing) {
        if (editing && !focused) {
            withFrameNanos { }
            runCatching { focus.requestFocus() }
        }
    }
    if (block.hasInlineMath && !editing) {
        MathLine(vm, block.spans, style, found, modifier, anywhere = true) { at ->
            value = value.copy(selection = TextRange(at.coerceIn(0, block.plainText.length)))
            editing = true
        }
        return
    }
    val styler = remember(block.spans, c.dark, found) { SpanStyler(block.spans, c.dark, found) }
    val geometry = remember { LineGeometry() }
    val scope = rememberCoroutineScope()
    BasicTextField(
        value = value,
        onValueChange = { next ->
            // Typing, or the caret moving, puts a tapped link's bar away.
            if (ed.linkBar?.run?.block == index && (next.text != value.text || next.selection != value.selection)) ed.linkBar = null
            val newline = next.text.indexOf('\n')
            if (newline >= 0) {
                // Enter: the line splits where the new line was typed (a paste of several lines
                // keeps only the first break for now).
                val text = next.text.removeRange(newline, newline + 1)
                ed.editText(index, text.replace("\n", " "))
                ed.split(index, newline)
                vm.edited()
                return@BasicTextField
            }
            if (next.text != value.text) {
                ed.editText(index, next.text, next.selection.takeIf { it.collapsed }?.end ?: -1)
                vm.edited()
            }
            value = next
            if (ed.focused == index) ed.selection = next.selection
        },
        textStyle = style,
        cursorBrush = SolidColor(c.accent),
        visualTransformation = styler,
        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
        onTextLayout = { geometry.layout = it },
        modifier = modifier
            .focusRequester(focus)
            .onFocusChanged { state ->
                focused = state.isFocused
                if (state.isFocused) {
                    editing = true
                    ed.pictureBar = null
                    ed.focused = index
                    ed.caretIn = true
                    ed.tableCell = null
                    ed.cellIn = false
                    ed.selection = value.selection
                } else {
                    editing = false
                    if (ed.linkBar?.run?.block == index) ed.linkBar = null
                    // The line stays the ribbon's target until another takes the caret.
                    if (ed.focused == index) ed.caretIn = false
                }
            }
            .onGloballyPositioned { coords ->
                geometry.coords = coords
                // The bar follows its link when the page scrolls or zooms.
                val bar = ed.linkBar
                if (bar != null && bar.run.block == index) {
                    val bounds = geometry.window(bar.run.start, bar.run.end)
                    if (bounds != null && bounds != bar.bounds) ed.linkBar = PageEditor.LinkBar(bar.run, bounds, bar.select)
                }
            }
            // A tap on a link selects all of it and shows its bar, once the field has put its
            // caret where the finger was.
            .glyphTaps(geometry) { at ->
                val run = ed.linkAt(index, at) ?: return@glyphTaps
                scope.launch {
                    withFrameNanos { }
                    val select = { range: TextRange ->
                        value = value.copy(selection = range)
                        ed.selection = range
                    }
                    select(TextRange(run.start, run.end))
                    val bounds = geometry.window(run.start, run.end) ?: return@launch
                    ed.linkBar = PageEditor.LinkBar(run, bounds, select)
                }
            }
            .onPreviewKeyEvent { event ->
                if (event.type == KeyEventType.KeyDown && event.key == Key.Backspace && value.selection == TextRange(0)) {
                    ed.joinBackward(index)
                    vm.edited()
                    true
                } else {
                    false
                }
            },
    )
}

/** Find on Page's matches in one line, and the current one, shaded behind the words. */
data class Found(val ranges: List<IntRange> = emptyList(), val current: IntRange? = null, val dark: Boolean = false) {
    fun shade(into: AnnotatedString.Builder) {
        val end = into.length
        for (r in ranges) {
            if (r.first >= end) continue
            val on = r == current
            val colour = when {
                dark && on -> Color(0xFFB8860B)
                dark -> Color(0xFF5E5222)
                on -> Color(0xFFFFB938)
                else -> Color(0xFFFFEE99)
            }
            into.addStyle(SpanStyle(background = colour), r.first, minOf(r.last + 1, end))
        }
    }
}

/** Draws a line's marks over the plain text the field edits (same characters, so offsets map 1:1). */
private class SpanStyler(
    private val spans: List<Span>,
    private val dark: Boolean,
    private val found: Found = Found(),
) : VisualTransformation {
    override fun filter(text: AnnotatedString): TransformedText {
        val styled = if (spans.joinToString("") { it.text } == text.text) annotate(spans, dark, found) else text
        return TransformedText(styled, OffsetMapping.Identity)
    }

    override fun equals(other: Any?) = other is SpanStyler && other.spans == spans && other.dark == dark && other.found == found
    override fun hashCode() = (spans.hashCode() * 31 + dark.hashCode()) * 31 + found.hashCode()
}

/** A span list as styled text. Near-black text reads as the page's own text colour in the dark. */
fun annotate(spans: List<Span>, dark: Boolean = false, found: Found = Found()): AnnotatedString = buildAnnotatedString {
    for (s in spans) {
        val decorations = listOfNotNull(
            if (s.underline || s.link != null) TextDecoration.Underline else null,
            if (s.strike) TextDecoration.LineThrough else null,
        )
        // Dark colours read light on the dark page, as their swatches show them.
        val colour = parseColour(s.colour)?.let { if (dark) readableOnDark(it) else it }
        val style = SpanStyle(
            fontWeight = if (s.bold) FontWeight.Bold else null,
            fontStyle = if (s.italic) FontStyle.Italic else null,
            textDecoration = if (decorations.isEmpty()) null else TextDecoration.combine(decorations),
            fontFamily = if (s.code || s.math) FontFamily.Monospace else familyOf(s.family),
            color = colour ?: if (s.link != null) linkColour(dark) else Color.Unspecified,
            background = parseColour(s.highlight) ?: if (s.code) Color(0x22808080) else Color.Unspecified,
            fontSize = when {
                s.script != null -> 0.75.em
                s.size != null -> (s.size * SP_PER_PT).sp
                else -> TextUnit.Unspecified
            },
            baselineShift = when (s.script) {
                "sup" -> BaselineShift.Superscript
                "sub" -> BaselineShift.Subscript
                else -> null
            },
        )
        val start = length
        append(s.text)
        addStyle(style, start, length)
    }
    found.shade(this)
}

/** A link's words: plain blue on the white page, a light blue on the dark one. */
fun linkColour(dark: Boolean): Color = if (dark) Color(0xFF84BFF4) else Color(0xFF0000FF)

/** A code block, edited in place in a fixed-width face. */
@Composable
private fun CodeBlock(vm: AppViewModel, ed: PageEditor, index: Int, block: Block) {
    val c = LocalChrome.current
    // A diagram is drawn; on a page being edited a tap shows its source, and Done draws it again.
    var source by remember(index) { mutableStateOf(false) }
    if (block.lang.trim().equals("mermaid", ignoreCase = true) && !source) {
        if (DiagramBlock(vm, block.text, onTap = if (ed.editable) ({ source = true }) else null)) return
    }
    if (source) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            Text("Done", color = c.accent, fontSize = 14.sp, fontWeight = FontWeight.Medium, modifier = Modifier.clickable(role = Role.Button) { source = false }.padding(horizontal = 8.dp, vertical = 6.dp))
        }
    }
    if (!ed.editable) {
        ReadOnlyCode(block.text, block.lang)
        return
    }
    var value by remember { mutableStateOf(TextFieldValue(block.text)) }
    if (value.text != block.text) value = TextFieldValue(block.text, TextRange(value.selection.start.coerceAtMost(block.text.length)))
    Box(Modifier.fillMaxWidth().padding(vertical = 4.dp).background(c.menuSelected).padding(10.dp)) {
        BasicTextField(
            value = value,
            onValueChange = { next ->
                if (next.text != value.text) {
                    ed.editCode(index, next.text)
                    vm.edited()
                }
                value = next
            },
            textStyle = TextStyle(fontFamily = FontFamily.Monospace, fontSize = 14.sp, color = c.pageText),
            cursorBrush = SolidColor(c.accent),
            modifier = Modifier.fillMaxWidth().onFocusChanged { state ->
                if (state.isFocused) {
                    ed.pictureBar = null
                    ed.focused = index
                    ed.caretIn = true
                    ed.tableCell = null
                    ed.cellIn = false
                } else if (ed.focused == index) {
                    ed.caretIn = false
                }
            },
        )
    }
}

@Composable
private fun ReadOnlyCode(text: String, label: String) {
    val c = LocalChrome.current
    Column(Modifier.fillMaxWidth().padding(vertical = 4.dp).background(c.menuSelected).horizontalScroll(rememberScrollState()).padding(10.dp)) {
        if (label.isNotBlank()) Text(label, fontSize = 11.sp, color = c.muted)
        Text(text, fontFamily = FontFamily.Monospace, fontSize = 14.sp, color = c.pageText)
    }
}

/**
 * One width per column, from its widest cell on one line (the head row in bold), between 96 and
 * 220 dp, so the column edges line up from row to row. Longer words wrap inside the column.
 */
@Composable
private fun tableColumnWidths(grid: List<List<List<Span>>>): List<androidx.compose.ui.unit.Dp> {
    val measurer = androidx.compose.ui.text.rememberTextMeasurer()
    val density = LocalDensity.current
    return remember(grid, density) { columnWidths(grid, measurer, density).map { it.dp } }
}

/** [tableColumnWidths] in dp, measured with [measurer] at [density]. Shared with Send > PDF. */
internal fun columnWidths(grid: List<List<List<Span>>>, measurer: androidx.compose.ui.text.TextMeasurer, density: Density): List<Float> {
    val columns = grid.maxOfOrNull { it.size } ?: 0
    return List(columns) { col ->
        val widest = grid.withIndex().maxOfOrNull { (r, row) ->
            val text = row.getOrNull(col)?.joinToString("") { it.text }.orEmpty()
            if (text.isEmpty()) 0
            else measurer.measure(AnnotatedString(text), TextStyle(fontSize = 15.sp, fontWeight = if (r == 0) FontWeight.Bold else null), maxLines = 1, density = density).size.width
        } ?: 0
        // 12 dp of padding, 4 for the caret and any bold or italic words
        (widest / density.density + 16f).coerceIn(96f, 220f)
    }
}

/** The table's columns: the widths it was given on the desktop where it has them, else measured. */
@Composable
private fun tableWidths(grid: List<List<List<Span>>>, look: TableLook?): List<androidx.compose.ui.unit.Dp> {
    val measured = tableColumnWidths(grid)
    return measured.mapIndexed { i, w -> look?.widths?.getOrNull(i)?.dp ?: w }
}

/** A table's frame, or nothing when its borders are hidden. */
private fun Modifier.tableEdge(look: TableLook?, colour: Color, width: androidx.compose.ui.unit.Dp) =
    if (look?.borderless == true) this else border(width, colour)

/** A cell's ground: its colour when it was given one. */
private fun Modifier.cellGround(look: TableLook?, row: Int, column: Int, c: Chrome) =
    look?.cell(row, column)?.shade?.let { background(NoteColors.cellShade(it, c.dark, c.page)) } ?: this

/** How a cell's words are set: its own alignment, or to the start. */
private fun cellAlign(look: TableLook?, row: Int, column: Int) = when (look?.cell(row, column)?.align) {
    'c' -> TextAlign.Center
    'r' -> TextAlign.End
    else -> TextAlign.Start
}

/**
 * A table's cells on its columns' [widths], each merged cell drawn once over all the rows and
 * columns it takes in. A row is as tall as its tallest cell; a merged cell taller than its rows
 * makes the last of them taller. [cell] draws one cell, filling the room it is given.
 */
@Composable
private fun TableGrid(rows: Int, widths: List<androidx.compose.ui.unit.Dp>, look: TableLook?, modifier: Modifier, cell: @Composable (CellSpan) -> Unit) {
    val columns = widths.size
    val places = remember(rows, columns, look) { (look ?: TableLook()).places(rows, columns) }
    Layout(
        content = { for (p in places) key(p.row, p.column) { Box { cell(p) } } },
        modifier = modifier,
    ) { measurables, _ ->
        val x = IntArray(columns + 1).also { for (i in 0 until columns) it[i + 1] = it[i] + widths[i].roundToPx() }
        val wide = IntArray(places.size) { i -> x[places[i].column + places[i].columns] - x[places[i].column] }
        val tall = IntArray(places.size) { i -> measurables[i].minIntrinsicHeight(wide[i]) }
        val heights = IntArray(rows)
        places.forEachIndexed { i, p -> if (p.rows == 1) heights[p.row] = maxOf(heights[p.row], tall[i]) }
        places.forEachIndexed { i, p ->
            if (p.rows > 1) {
                val have = (p.row until p.row + p.rows).sumOf { heights[it] }
                if (tall[i] > have) heights[p.row + p.rows - 1] += tall[i] - have
            }
        }
        val y = IntArray(rows + 1).also { for (i in 0 until rows) it[i + 1] = it[i] + heights[i] }
        val placed = measurables.mapIndexed { i, m -> m.measure(Constraints.fixed(wide[i], y[places[i].row + places[i].rows] - y[places[i].row])) }
        layout(x[columns], y[rows]) { placed.forEachIndexed { i, p -> p.place(x[places[i].column], y[places[i].row]) } }
    }
}

/** Find on Page's matches in one table cell, and the current one when it is there. */
private fun cellFound(found: List<FindHit>, current: FindHit?, p: CellSpan, dark: Boolean) = Found(
    found.filter { it.row == p.row && it.column == p.column }.map { it.range },
    current?.takeIf { it.row == p.row && it.column == p.column }?.range,
    dark,
)

@Composable
private fun TableBlock(block: Block, found: List<FindHit> = emptyList(), current: FindHit? = null) {
    val c = LocalChrome.current
    val grid = TableEdit.grid(block)
    val look = block.look
    val widths = tableWidths(grid, look)
    TableGrid(grid.size, widths, look, Modifier.padding(vertical = 4.dp).horizontalScroll(rememberScrollState()).tableEdge(look, c.rule, 1.dp)) { p ->
        val marks = cellFound(found, current, p, c.dark)
        val bring = remember { BringIntoViewRequester() }
        LaunchedEffect(marks.current) { if (marks.current != null) runCatching { bring.bringIntoView() } }
        Box(Modifier.fillMaxSize().bringIntoViewRequester(bring).cellGround(look, p.row, p.column, c).tableEdge(look, c.rule, 0.5.dp).padding(6.dp)) {
            Text(
                annotate(grid.getOrNull(p.row)?.getOrNull(p.column).orEmpty(), c.dark, marks),
                fontSize = 15.sp,
                fontWeight = if (p.row == 0) FontWeight.Bold else null,
                color = c.pageText,
                textAlign = cellAlign(look, p.row, p.column),
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}

/**
 * A table with more cells than the phone shows (a long ragged row can make one): its first rows
 * and columns, read only. The block itself is left whole, so the page keeps every cell.
 */
@Composable
private fun LargeTable(block: Block) {
    val c = LocalChrome.current
    val (rows, columns) = TableEdit.size(block)
    val shown = remember(block) { TableEdit.preview(block) }
    Column {
        TableBlock(shown)
        Text(
            "This table has $rows rows and $columns columns, more than can be shown or changed here. " +
                "Its first ${TableEdit.rowCount(shown)} rows and ${TableEdit.columnCount(shown)} columns are shown; the rest is kept as it is.",
            color = c.muted,
            fontSize = 13.sp,
        )
    }
}

/** A table on a page being edited: every cell is a field of its own (a merged cell, one field). */
@Composable
private fun EditableTable(vm: AppViewModel, ed: PageEditor, index: Int, block: Block, found: List<FindHit> = emptyList(), current: FindHit? = null) {
    val c = LocalChrome.current
    val grid = TableEdit.grid(block)
    val look = block.look
    val widths = tableWidths(grid, look)
    // Hidden borders show faintly only while the caret is in this table, so its cells can be
    // found; elsewhere the table reads as words in columns.
    val inside = ed.cellIn && ed.tableCell?.first == index
    val edge = when {
        look?.borderless != true -> c.rule
        inside -> c.rule.copy(alpha = 0.35f)
        else -> Color.Transparent
    }
    TableGrid(grid.size, widths, look, Modifier.padding(vertical = 4.dp).horizontalScroll(rememberScrollState()).border(1.dp, edge)) { p ->
        Box(Modifier.fillMaxSize().cellGround(look, p.row, p.column, c).border(0.5.dp, edge).padding(6.dp)) {
            CellField(
                vm, ed, index, p.row, p.column, grid.getOrNull(p.row)?.getOrNull(p.column).orEmpty(),
                head = p.row == 0, align = cellAlign(look, p.row, p.column), found = cellFound(found, current, p, c.dark),
            )
        }
    }
}

@Composable
private fun CellField(vm: AppViewModel, ed: PageEditor, index: Int, row: Int, column: Int, spans: List<Span>, head: Boolean, align: TextAlign = TextAlign.Start, found: Found = Found()) {
    val c = LocalChrome.current
    val text = spans.joinToString("") { it.text }
    var value by remember { mutableStateOf(TextFieldValue(text)) }
    // The cell can change from outside the field (undo, a row put in above): follow it.
    if (value.text != text) value = TextFieldValue(text, TextRange(value.selection.start.coerceAtMost(text.length)))
    val focus = remember { FocusRequester() }
    val me = Triple(index, row, column)
    LaunchedEffect(ed.cellFocus) {
        if (ed.cellFocus == me) {
            runCatching { focus.requestFocus() }
            ed.cellFocus = null
        }
    }
    val styler = remember(spans, c.dark, found) { SpanStyler(spans, c.dark, found) }
    // The current match of Find on Page scrolls into view.
    val bring = remember { BringIntoViewRequester() }
    LaunchedEffect(found.current) { if (found.current != null) runCatching { bring.bringIntoView() } }
    BasicTextField(
        value = value,
        onValueChange = { next ->
            // A cell is one paragraph: a new line becomes a space.
            val clean = if ('\n' in next.text) next.copy(text = next.text.replace('\n', ' ')) else next
            if (clean.text != value.text) {
                ed.editCell(index, row, column, clean.text, clean.selection.takeIf { it.collapsed }?.end ?: -1)
                vm.edited()
            }
            value = clean
            // HOME's commands work on what is selected here (or the word the caret is in).
            if (ed.tableCell == me) ed.cellSelection = clean.selection
        },
        textStyle = TextStyle(fontSize = 15.sp, color = c.pageText, fontWeight = if (head) FontWeight.Bold else null, textAlign = align),
        cursorBrush = SolidColor(c.accent),
        visualTransformation = styler,
        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
        // the whole cell takes a tap, not just its words
        modifier = Modifier.fillMaxWidth().bringIntoViewRequester(bring).focusRequester(focus).onFocusChanged { state ->
            if (state.isFocused) {
                ed.pictureBar = null
                // HOME's marks, fonts and colours work in the cell; lists, indents and styles,
                // which belong to whole lines, don't reach in.
                ed.focused = index
                ed.caretIn = false
                ed.tableCell = me
                ed.cellSelection = value.selection
                ed.cellIn = true
            } else if (ed.tableCell == me) {
                // The cell stays the table menu's target until another field takes the caret.
                ed.cellIn = false
            }
        },
    )
}

/** A picture as drawn: the bitmap (scaled down when very large) and the file's own width in pixels. */
private class Picture(val bitmap: android.graphics.Bitmap, val ownWidth: Int)

/** Where a picture's resize handles sit: -1 start or top, 0 the middle, 1 end or bottom. */
private enum class PictureHandle(val ax: Int, val ay: Int, val at: Alignment) {
    TopStart(-1, -1, Alignment.TopStart), Top(0, -1, Alignment.TopCenter), TopEnd(1, -1, Alignment.TopEnd),
    Start(-1, 0, Alignment.CenterStart), End(1, 0, Alignment.CenterEnd),
    BottomStart(-1, 1, Alignment.BottomStart), Bottom(0, 1, Alignment.BottomCenter), BottomEnd(1, 1, Alignment.BottomEnd),
}

/** A handle drag under way: the picture's width (dp) when it began and how far the finger has gone. */
private class HandleDrag {
    var start = 0f
    var moved = Offset.Zero
}

/** How far a chosen picture's dashed frame stands outside it. */
private val PICTURE_FRAME_GAP = 6.5.dp

/**
 * A picture on the page. A tap opens it in another app. On a page that can be edited, a long
 * press chooses it: a dashed frame with round handles (drag one to resize; the shape is kept)
 * and the picture's bar above.
 */
@Composable
private fun ImageBlock(vm: AppViewModel, ed: PageEditor, index: Int, block: Block) {
    val c = LocalChrome.current
    val density = LocalDensity.current
    val pageDir = ed.doc.path
    val src = block.src
    val alt = block.alt
    val focusManager = LocalFocusManager.current
    val current by rememberUpdatedState(block)
    var coords by remember { mutableStateOf<androidx.compose.ui.layout.LayoutCoordinates?>(null) }
    // The width (dp) while a handle is dragged; written to the page when the finger lifts.
    var live by remember(block.src, block.width) { mutableStateOf<Float?>(null) }
    val chosen = ed.pictureBar?.index == index
    val gap = with(density) { PICTURE_FRAME_GAP.toPx() }
    val taps = Modifier
        .onGloballyPositioned { co ->
            coords = co
            val bar = ed.pictureBar
            if (bar != null && bar.index == index) {
                val box = co.boundsInWindow().inflate(gap)
                if (box != bar.bounds) ed.pictureBar = PageEditor.PictureBar(index, box)
            }
        }
        .pointerInput(index, ed.editable) {
            detectTapGestures(
                onTap = {
                    ed.pictureBar = null
                    ed.openRequest = current.src
                },
                onLongPress = {
                    if (ed.editable) {
                        focusManager.clearFocus()
                        coords?.takeIf { it.isAttached }?.let { ed.pictureBar = PageEditor.PictureBar(index, it.boundsInWindow().inflate(gap)) }
                    }
                },
            )
        }
    val picture by produceState<Picture?>(null, pageDir, src) {
        value = withContext(Dispatchers.IO) {
            runCatching {
                // Only pictures kept in the page's own folder are drawn.
                val file = pageFile(pageDir, src) ?: return@runCatching null
                val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                BitmapFactory.decodeFile(file.path, bounds)
                var sample = 1
                while (bounds.outWidth / sample > 2048 || bounds.outHeight / sample > 2048) sample *= 2
                BitmapFactory.decodeFile(file.path, BitmapFactory.Options().apply { inSampleSize = sample })?.let { Picture(it, bounds.outWidth) }
            }.getOrNull()
        }
    }
    val p = picture
    if (p == null) {
        Text(if (alt.isNotBlank()) "[picture: $alt]" else "[picture]", color = c.muted, fontSize = 14.sp, modifier = taps)
        return
    }
    val b = p.bitmap
    val aspect = b.width.toFloat() / b.height.coerceAtLeast(1)
    BoxWithConstraints(Modifier.padding(vertical = 4.dp)) {
        val widest = maxWidth
        // Its own size, or the width the page gives it; never wider than the page.
        val wanted = live?.dp ?: block.width?.toFloat()?.dp ?: with(density) { p.ownWidth.toDp() }
        val shown = minOf(wanted, widest)
        Box(Modifier.width(shown).aspectRatio(aspect)) {
            Image(
                b.asImageBitmap(),
                contentDescription = alt.ifBlank { null },
                contentScale = ContentScale.FillBounds,
                modifier = Modifier.fillMaxSize().then(taps).then(
                    if (chosen) Modifier.drawWithContent { drawContent(); pictureFrame(gap, c.dark) } else Modifier,
                ),
            )
            if (chosen && ed.editable) {
                // One drag at a time, kept across the redraws the drag itself causes.
                val grab = remember { HandleDrag() }
                for (h in PictureHandle.entries) {
                    PictureHandleDot(h, c.accent) { phase, drag ->
                        when (phase) {
                            0 -> { grab.start = shown.value; grab.moved = Offset.Zero }
                            1 -> {
                                grab.moved += drag
                                // Sideways handles follow the finger across, top and bottom ones up and down.
                                val m = grab.moved
                                val grow = with(density) { if (h.ax != 0) (h.ax * m.x).toDp().value else (h.ay * m.y).toDp().value * aspect }
                                // At least 48 dp, unless the page itself is narrower than that.
                                live = (grab.start + grow).coerceIn(minOf(48f, widest.value), widest.value)
                            }
                            else -> {
                                live?.let { w -> ed.setPictureWidth(index, w.toDouble()); vm.edited() }
                                live = null
                            }
                        }
                    }
                }
            }
        }
    }
}

/**
 * A file kept with the page, as its card: its icon over its name. A tap asks, then opens it in
 * another app; on a page that can be edited, a long press chooses it (a dashed frame and its bar).
 */
@Composable
private fun FileBlock(ed: PageEditor, index: Int, card: FileCard) {
    val c = LocalChrome.current
    val focusManager = LocalFocusManager.current
    val gap = with(LocalDensity.current) { PICTURE_FRAME_GAP.toPx() }
    var coords by remember { mutableStateOf<androidx.compose.ui.layout.LayoutCoordinates?>(null) }
    val current by rememberUpdatedState(card)
    val chosen = ed.pictureBar?.index == index
    Column(
        Modifier.padding(vertical = 4.dp)
            .width(86.dp)
            .onGloballyPositioned { co ->
                coords = co
                val bar = ed.pictureBar
                if (bar != null && bar.index == index) {
                    val box = co.boundsInWindow().inflate(gap)
                    if (box != bar.bounds) ed.pictureBar = PageEditor.PictureBar(index, box)
                }
            }
            .pointerInput(index, ed.editable) {
                detectTapGestures(
                    onTap = {
                        ed.pictureBar = null
                        ed.openFileAsk = current.src
                    },
                    onLongPress = {
                        if (ed.editable) {
                            focusManager.clearFocus()
                            coords?.takeIf { it.isAttached }?.let { ed.pictureBar = PageEditor.PictureBar(index, it.boundsInWindow().inflate(gap)) }
                        }
                    },
                )
            }
            .then(if (chosen) Modifier.drawWithContent { drawContent(); pictureFrame(gap, c.dark) } else Modifier)
            .semantics(mergeDescendants = true) { contentDescription = card.alt.ifBlank { card.name } }
            .padding(top = 12.dp, bottom = 7.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        FileIcon(card.label)
        Spacer(Modifier.height(10.dp))
        Text(
            card.name,
            color = c.pageText,
            fontSize = 14.sp,
            lineHeight = 19.5.sp,
            textAlign = TextAlign.Center,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.width(81.dp),
        )
    }
}

/** A file's icon, as the desktop app draws it for the page: a page with a turned corner and the file's kind on it. */
@Composable
private fun FileIcon(label: String) {
    val ink = Color(0xFF6F42C1)
    Box(Modifier.size(29.dp, 34.dp), contentAlignment = Alignment.TopCenter) {
        androidx.compose.foundation.Canvas(Modifier.fillMaxSize()) {
            val sx = size.width / 96f
            val sy = size.height / 112f
            val sheet = androidx.compose.ui.graphics.Path().apply {
                moveTo(12 * sx, 3 * sy)
                lineTo(62 * sx, 3 * sy)
                lineTo(84 * sx, 25 * sy)
                lineTo(84 * sx, 109 * sy)
                lineTo(12 * sx, 109 * sy)
                close()
            }
            drawPath(sheet, Color.White)
            drawPath(sheet, ink, style = androidx.compose.ui.graphics.drawscope.Stroke(6 * sx))
            val corner = androidx.compose.ui.graphics.Path().apply {
                moveTo(62 * sx, 3 * sy)
                lineTo(62 * sx, 27 * sy)
                lineTo(84 * sx, 27 * sy)
                close()
            }
            drawPath(corner, ink)
        }
        if (label.isNotEmpty()) {
            Text(
                label,
                color = ink,
                fontSize = 6.sp,
                fontWeight = FontWeight.Bold,
                maxLines = 1,
                modifier = Modifier.padding(top = 17.dp),
            )
        }
    }
}

/** A chosen picture's frame: grey dashes on a faint line, [gap] pixels outside it. */
private fun androidx.compose.ui.graphics.drawscope.DrawScope.pictureFrame(gap: Float, dark: Boolean) {
    val line = 1.dp.toPx()
    val topLeft = Offset(-gap, -gap)
    val box = androidx.compose.ui.geometry.Size(size.width + 2 * gap, size.height + 2 * gap)
    drawRect(if (dark) Color(0xFF373737) else Color(0xFFDDDDDD), topLeft, box, style = androidx.compose.ui.graphics.drawscope.Stroke(line))
    val dash = 2.dp.toPx()
    drawRect(
        Color(0xFF939393), topLeft, box,
        style = androidx.compose.ui.graphics.drawscope.Stroke(line, pathEffect = androidx.compose.ui.graphics.PathEffect.dashPathEffect(floatArrayOf(dash, dash))),
    )
}

/**
 * One round resize handle on a chosen picture's frame, centred on its corner or side (pushed out
 * to the frame). [onDrag] hears 0 when a drag starts, 1 with each move, 2 when it ends.
 */
@Composable
private fun BoxScope.PictureHandleDot(h: PictureHandle, ring: Color, onDrag: (Int, Offset) -> Unit) {
    val touch = 40.dp
    // The gesture outlives a redraw; it always calls the newest [onDrag] (the picture's size changes).
    val drag by rememberUpdatedState(onDrag)
    Box(
        Modifier.align(h.at)
            .layout { measurable, _ ->
                val side = touch.roundToPx()
                val out = PICTURE_FRAME_GAP.roundToPx()
                val placeable = measurable.measure(androidx.compose.ui.unit.Constraints.fixed(side, side))
                // No room taken: the handle is drawn over the frame, centred on its point.
                layout(0, 0) { placeable.place(-side / 2 + h.ax * out, -side / 2 + h.ay * out) }
            }
            .pointerInput(h) {
                // Taken from the first touch (no slop), so the handle stays under the finger and the
                // page doesn't scroll.
                awaitEachGesture {
                    val down = awaitFirstDown()
                    down.consume()
                    drag(0, Offset.Zero)
                    while (true) {
                        val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                        if (!change.pressed) break
                        val step = change.positionChange()
                        change.consume()
                        if (step != Offset.Zero) drag(1, step)
                    }
                    drag(2, Offset.Zero)
                }
            }
            .drawBehind {
                val outer = 9.25.dp.toPx()
                drawCircle(ring, outer)
                drawCircle(Color.White, outer - 1.5.dp.toPx())
            },
    )
}

/** The bar's pen on a narrow phone: draws, and wears a small cross while drawing (tap to stop). */
@Composable
private fun PenButton(drawing: Boolean, icon: ImageVector, enabled: Boolean, onClick: () -> Unit) {
    val c = LocalChrome.current
    val label = if (drawing) "Stop drawing" else "Draw"
    Box(
        Modifier.width(48.dp).fillMaxHeight().clickable(enabled = enabled, role = Role.Button, onClickLabel = label, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Box {
            Icon(icon, contentDescription = label, tint = if (enabled) c.onBar else c.onBarDim, modifier = Modifier.size(24.dp))
            if (drawing) {
                Box(Modifier.align(Alignment.TopStart).offset((-4).dp, (-4).dp).size(12.dp).background(c.onBar, CircleShape), contentAlignment = Alignment.Center) {
                    Icon(NoteIcons.Close, contentDescription = null, tint = c.bar, modifier = Modifier.size(9.dp))
                }
            }
        }
    }
}

/** The narrow card's pens: the red and the green pen and the yellow highlighter from the rack. */
private val NARROW_RACK = listOf(1, 3, 4)

/**
 * Drawing on a narrow phone: a card under the bar with the pens, the eraser and the selection
 * tools; the tool in use is underlined. ">" folds it to that tool alone, at the right edge.
 */
@Composable
private fun DrawCard(tool: Int, modifier: Modifier, onTool: (Int) -> Unit) {
    val c = LocalChrome.current
    var folded by rememberSaveable { mutableStateOf(false) }
    val shape = RoundedCornerShape(8.dp)
    Box(modifier.padding(top = 10.dp, end = if (folded) 15.dp else 0.dp), contentAlignment = if (folded) Alignment.TopEnd else Alignment.TopCenter) {
        Row(Modifier.height(53.dp).shadow(6.dp, shape).background(c.menu, shape).padding(end = 7.dp), verticalAlignment = Alignment.CenterVertically) {
            val fold = if (folded) "Show the pens" else "Fold the pens"
            Box(Modifier.width(34.dp).fillMaxHeight().clickable(role = Role.Button, onClickLabel = fold) { folded = !folded }, contentAlignment = Alignment.Center) {
                Icon(if (folded) NoteIcons.Back else NoteIcons.Forward, contentDescription = fold, tint = c.accent, modifier = Modifier.size(18.dp))
            }
            for (i in if (folded) listOf(tool) else NARROW_RACK + ERASER) {
                val nib = InkLayer.RACK.getOrNull(i)
                val colour = nib?.let { inkColour(it.colour, c.dark, highlighter = false) }
                val (icon, band) = when {
                    i == LASSO -> NoteIcons.Lasso to null
                    nib == null -> NoteIcons.Eraser to null
                    nib.isHighlighter -> NoteIcons.MarkerTip to NoteIcons.MarkerBand
                    else -> NoteIcons.PenTip to NoteIcons.PenBand
                }
                val label = nib?.label ?: if (i == LASSO) "Lasso select" else "Stroke Eraser"
                CardTool(icon, label, band, colour, selected = i == tool) { onTool(i) }
            }
            if (!folded) {
                CardTool(NoteIcons.Select, "Shape select", selected = false, enabled = false) {}
                CardTool(NoteIcons.Lasso, "Lasso select", selected = tool == LASSO) { onTool(LASSO) }
            }
        }
    }
}

/** A tool on the narrow pen card: [icon] in the card's colour, with its [band] over it in [ink]. */
@Composable
private fun CardTool(icon: ImageVector, label: String, band: ImageVector? = null, ink: Color? = null, selected: Boolean, enabled: Boolean = true, onClick: () -> Unit) {
    val c = LocalChrome.current
    Box(
        Modifier.width(40.dp).fillMaxHeight().clickable(enabled = enabled, role = Role.Button, onClickLabel = label, onClick = onClick)
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) {
        Box(Modifier.size(24.dp)) {
            Icon(icon, contentDescription = null, tint = if (enabled) c.ribbonIcon else c.ribbonDisabled, modifier = Modifier.matchParentSize())
            if (band != null && ink != null) Icon(band, contentDescription = null, tint = if (enabled) ink else ink.copy(alpha = 0.45f), modifier = Modifier.matchParentSize())
        }
        if (selected) Box(Modifier.align(Alignment.BottomCenter).width(26.dp).height(3.dp).background(c.accent))
    }
}

/**
 * Typing on a narrow phone: the commands in one row on the keyboard. The round button at the
 * right jumps to the far end of the row, and back.
 */
@Composable
private fun CommandRow(vm: AppViewModel, ed: PageEditor, recording: Boolean, onPicture: () -> Unit, onVoice: () -> Unit, onAudio: () -> Unit, onFile: () -> Unit, onLink: () -> Unit) {
    val c = LocalChrome.current
    // Read so the marks follow every edit and every move of the caret.
    ed.revision
    ed.selection
    ed.cellSelection
    val span = ed.spanAtCaret()
    val scroll = rememberScrollState()
    val scope = rememberCoroutineScope()
    val mark = { m: SpanEdit.Mark ->
        ed.toggleMark(m)
        vm.edited()
    }
    Column(Modifier.fillMaxWidth().background(c.ribbon)) {
        Box(Modifier.fillMaxWidth().height(1.dp).background(c.divider))
        Box(Modifier.fillMaxWidth().height(48.dp)) {
            Row(Modifier.fillMaxSize().horizontalScroll(scroll), verticalAlignment = Alignment.CenterVertically) {
                // In a table cell the line commands (to-do, lists, indents, voice, link) don't
                // reach in, as on the wide ribbon; the marks and the highlight do.
                val text = !ed.cellIn
                if (text) RowCommand(NoteIcons.Task, "To Do") { ed.toggleList(ordered = false, task = true); vm.edited() }
                RowCommand(NoteIcons.Camera, "Pictures", onClick = onPicture)
                if (text) RowCommand(NoteIcons.Dictate, "Voice", onClick = onVoice)
                RowCommand(NoteIcons.Mic, "Audio", active = recording, onClick = onAudio)
                RowCommand(NoteIcons.Attach, "File", onClick = onFile)
                TableControl(vm, ed) { insert -> RowCommand(NoteIcons.Table, "Table", onClick = insert) }
                TextRowCommands(vm, ed, span, mark, onLink, inCell = !text)
                // Room so the last command clears the round button.
                Spacer(Modifier.width(46.dp))
            }
            val atEnd = !scroll.canScrollForward
            val round = RoundedCornerShape(topStart = 24.dp, bottomStart = 24.dp)
            val label = if (atEnd) "First commands" else "More commands"
            // Turned sideways the whole row fits, and there is nowhere to jump.
            if (scroll.maxValue > 0) Box(
                Modifier.align(Alignment.CenterEnd).width(46.dp).fillMaxHeight().shadow(4.dp, round).background(c.ribbon, round)
                    .clickable(role = Role.Button, onClickLabel = label) { scope.launch { scroll.animateScrollTo(if (atEnd) 0 else scroll.maxValue) } },
                contentAlignment = Alignment.Center,
            ) {
                Icon(if (atEnd) NoteIcons.Back else NoteIcons.Forward, contentDescription = label, tint = c.accent, modifier = Modifier.size(20.dp))
            }
        }
    }
}

/**
 * The command row's commands for the words in a line: lists, indents, marks, highlight, link.
 * In a table cell ([inCell]) only the marks and the highlight, as on the wide ribbon.
 */
@Composable
private fun TextRowCommands(vm: AppViewModel, ed: PageEditor, span: Span?, mark: (SpanEdit.Mark) -> Unit, onLink: () -> Unit, inCell: Boolean = false) {
    if (!inCell) {
        RowCommand(NoteIcons.Bullets, "Bullets") { ed.toggleList(ordered = false, task = false); vm.edited() }
        RowCommand(NoteIcons.Numbers, "Numbering") { ed.toggleList(ordered = true, task = false); vm.edited() }
        RowCommand(NoteIcons.Outdent, "Decrease Indent") { ed.indent(-1); vm.edited() }
        RowCommand(NoteIcons.Indent, "Increase Indent") { ed.indent(1); vm.edited() }
    }
    RowCommand(NoteIcons.Bold, "Bold", active = ed.markActive(SpanEdit.Mark.Bold)) { mark(SpanEdit.Mark.Bold) }
    RowCommand(NoteIcons.Italic, "Italic", active = ed.markActive(SpanEdit.Mark.Italic)) { mark(SpanEdit.Mark.Italic) }
    RowCommand(NoteIcons.Underline, "Underline", active = ed.markActive(SpanEdit.Mark.Underline)) { mark(SpanEdit.Mark.Underline) }
    RowCommand(NoteIcons.Strike, "Strikethrough", active = ed.markActive(SpanEdit.Mark.Strike)) { mark(SpanEdit.Mark.Strike) }
    // One tap marks the words yellow, or takes the highlight off.
    RowCommand(NoteIcons.Highlighter, "Highlight", active = span?.highlight != null) {
        val off = span?.highlight != null
        ed.setSpan { it.copy(highlight = if (off) null else "#FFFF00") }
        vm.edited()
    }
    if (!inCell) RowCommand(NoteIcons.Link, "Link", onClick = onLink)
}

@Composable
private fun RowCommand(icon: ImageVector, label: String, active: Boolean = false, onClick: () -> Unit) {
    val c = LocalChrome.current
    Box(
        Modifier.width(52.4.dp).fillMaxHeight().background(if (active) c.ribbonPressed else Color.Transparent)
            .clickable(role = Role.Button, onClickLabel = label, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, contentDescription = label, tint = c.ribbonIcon, modifier = Modifier.size(24.dp))
    }
}

/**
 * Find on Page, in the bar's place: the words to find, how many there are and which one is
 * shown, and the previous and next ones. The arrow (or Back) closes it.
 */
@Composable
private fun FindBar(ed: PageEditor, onClose: () -> Unit) {
    val c = LocalChrome.current
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }
    ed.revision
    val hits = ed.findHits()
    val n = hits.size
    val at = ed.findAt.coerceIn(0, (n - 1).coerceAtLeast(0))
    val query = ed.find.orEmpty()
    val step = { by: Int -> if (n > 0) ed.findAt = (at + by + n) % n }
    Row(Modifier.fillMaxWidth().height(barHeight()).background(c.bar), verticalAlignment = Alignment.CenterVertically) {
        BarIcon(NoteIcons.Arrow, "Close find", onClick = onClose)
        Box(Modifier.weight(1f).padding(start = 8.dp), contentAlignment = Alignment.CenterStart) {
            BasicTextField(
                value = query,
                onValueChange = {
                    ed.find = it.replace("\n", " ")
                    ed.findAt = 0
                },
                singleLine = true,
                textStyle = TextStyle(color = c.onBar, fontSize = 18.sp),
                cursorBrush = SolidColor(c.onBar),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { step(1) }),
                modifier = Modifier.fillMaxWidth().focusRequester(focus),
            )
            if (query.isEmpty()) Text("Find on page", color = c.onBarDim, fontSize = 18.sp)
        }
        if (query.isNotBlank()) {
            Text(if (n == 0) "No matches" else "${at + 1} of $n", color = c.onBarDim, fontSize = 14.sp, maxLines = 1, modifier = Modifier.padding(horizontal = 6.dp))
        }
        BarIcon(NoteIcons.Up, "Previous match", enabled = n > 1) { step(-1) }
        BarIcon(NoteIcons.Down, "Next match", enabled = n > 1) { step(1) }
    }
}
