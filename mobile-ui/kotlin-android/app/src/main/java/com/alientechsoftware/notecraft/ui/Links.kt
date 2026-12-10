package com.alientechsoftware.notecraft.ui

import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.webkit.MimeTypeMap
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Text
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextRange
import androidx.core.content.FileProvider
import com.alientechsoftware.notecraft.core.LinkTarget
import java.io.File

/** Where a line's words are: its text layout and its place on screen, for taps on links. */
internal class LineGeometry {
    var layout: TextLayoutResult? = null
    var coords: LayoutCoordinates? = null

    /** The character drawn under [p] (the line's own pixels), or null beside the words. */
    fun charAt(p: Offset): Int? {
        val l = layout ?: return null
        val o = l.getOffsetForPosition(p)
        return listOf(o, o - 1).firstOrNull { it in 0 until l.layoutInput.text.length && l.getBoundingBox(it).contains(p) }
    }

    /** The box round characters [start] to [end], in window pixels. */
    fun window(start: Int, end: Int): Rect? {
        val l = layout ?: return null
        val c = coords?.takeIf { it.isAttached } ?: return null
        val last = end.coerceAtMost(l.layoutInput.text.length)
        if (start >= last) return null
        val box = l.getPathForRange(start, last).getBounds()
        return Rect(c.localToWindow(box.topLeft), c.localToWindow(box.bottomRight))
    }
}

/**
 * Calls [onTap] with the character under a short tap that lands on the words. The tap is only
 * watched (the first pass, nothing consumed), so the text field still puts its caret there.
 */
internal fun Modifier.glyphTaps(geometry: LineGeometry, onTap: (Int) -> Unit): Modifier = pointerInput(geometry) {
    awaitEachGesture {
        val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
        val up = waitForUpOrCancellation(PointerEventPass.Initial) ?: return@awaitEachGesture
        if (up.uptimeMillis - down.uptimeMillis > viewConfiguration.longPressTimeoutMillis) return@awaitEachGesture
        if ((up.position - down.position).getDistance() > viewConfiguration.touchSlop) return@awaitEachGesture
        geometry.charAt(up.position)?.let(onTap)
    }
}

/**
 * A tapped link's bar, as phone note apps show it: Open Link, Edit Link, Remove Link, then
 * Cut, Copy, Paste (when there is text to paste) and Select All for the link's words.
 */
@Composable
internal fun LinkBarMenu(vm: AppViewModel, ed: PageEditor, bar: PageEditor.LinkBar, onEdit: (PageEditor.LinkRun) -> Unit) {
    val context = LocalContext.current
    val clipboard = context.getSystemService(ClipboardManager::class.java)
    val run = bar.run
    val items = buildList<Pair<String, () -> Unit>> {
        // Open Link and Copy leave the caret after the link: the words stay as they were. The
        // page opens the link, so the bar going away doesn't stop it half way.
        add("Open Link" to {
            bar.select(TextRange(run.end))
            ed.linkBar = null
            ed.openRequest = run.address
        })
        add("Edit Link" to { ed.linkBar = null; onEdit(run) })
        add("Remove Link" to { ed.linkBar = null; ed.removeLink(run); vm.edited() })
        add("Cut" to {
            ed.linkBar = null
            clipboard?.setPrimaryClip(ClipData.newPlainText(null, run.text))
            ed.replaceRange(run.block, run.start, run.end, "")
            vm.edited()
        })
        add("Copy" to {
            bar.select(TextRange(run.end))
            ed.linkBar = null
            clipboard?.setPrimaryClip(ClipData.newPlainText(null, run.text))
        })
        if (clipboard?.hasPrimaryClip() == true) {
            add("Paste" to {
                ed.linkBar = null
                val text = clipboard.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)?.toString().orEmpty()
                // A line holds one line: breaks in what is pasted become spaces.
                if (text.isNotEmpty()) {
                    ed.replaceRange(run.block, run.start, run.end, text.replace(Regex("\\s*\\R\\s*"), " "))
                    vm.edited()
                }
            })
        }
        add("Select All" to {
            ed.linkBar = null
            bar.select(TextRange(0, ed.blocks.getOrNull(run.block)?.plainText?.length ?: 0))
        })
    }
    MenuBar(bar.bounds, items)
}

/**
 * Open Link: a web address goes to the app that takes it, a notebook, section or page opens
 * here, and a file in a notebook (an attachment, a recording) opens in an app that reads it.
 */
internal suspend fun openLink(context: Context, vm: AppViewModel, href: String) {
    when (val target = vm.resolveLink(href) ?: return) {
        is LinkTarget.Web -> view(context, vm, Intent(Intent.ACTION_VIEW, Uri.parse(target.url)), "No app on this phone opens that link.")
        is LinkTarget.Node -> vm.openLinked(target.path)
        is LinkTarget.File -> {
            val file = File(target.path)
            val uri = runCatching { FileProvider.getUriForFile(context, "${context.packageName}.files", file) }.getOrNull()
            if (uri == null || !file.isFile) {
                vm.message = "That file can't be opened from here."
                return
            }
            val type = MimeTypeMap.getSingleton().getMimeTypeFromExtension(file.extension.lowercase()) ?: "application/octet-stream"
            view(context, vm, Intent(Intent.ACTION_VIEW).setDataAndType(uri, type).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION), "No app on this phone opens that file.")
        }
        is LinkTarget.Missing -> vm.message = "What that link leads to isn't there any more."
        is LinkTarget.Outside -> vm.message = "That link leads outside the notebooks, so it won't open."
    }
}

private fun view(context: Context, vm: AppViewModel, intent: Intent, none: String) {
    try {
        context.startActivity(intent)
    } catch (_: ActivityNotFoundException) {
        vm.message = none
    } catch (_: SecurityException) {
        vm.message = none
    }
}

/**
 * INSERT > Link and Edit Link: the words to show and the address, each under its own label, as
 * phone note apps ask for them. The words start as [selected]; Done needs an address.
 */
@Composable
internal fun LinkDialog(selected: String, initialAddress: String = "", onDone: (String, String) -> Unit, onDismiss: () -> Unit) {
    val c = LocalChrome.current
    var text by remember { mutableStateOf(selected) }
    var address by remember { mutableStateOf(initialAddress) }
    val first = remember { FocusRequester() }
    val second = remember { FocusRequester() }
    val done = {
        val a = address.trim()
        if (a.isNotEmpty()) {
            onDone(text, fullAddress(a, initialAddress))
            onDismiss()
        }
    }
    LaunchedEffect(Unit) { runCatching { first.requestFocus() } }
    val screen = LocalConfiguration.current.screenWidthDp.dp
    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Column(
            Modifier.width(minOf(288.dp, screen - 32.dp))
                .background(if (c.dark) Color(0xFF141414) else Color.White, RoundedCornerShape(2.dp))
                .padding(top = 24.dp, bottom = 13.5.dp),
        ) {
            DialogTitle("Link")
            Spacer(Modifier.height(15.4.dp))
            FieldLabel("Text to display")
            Spacer(Modifier.height(4.9.dp))
            DialogField(text, { text = it }, "Text to display", first, KeyboardOptions(imeAction = ImeAction.Next), KeyboardActions(onNext = { runCatching { second.requestFocus() } }))
            Spacer(Modifier.height(22.4.dp))
            FieldLabel("Address")
            Spacer(Modifier.height(4.9.dp))
            DialogField(
                address, { address = it }, "Address", second,
                // The web-address keyboard: with the ordinary one, the phone's keyboard keeps showing
                // the first field's Next key on this one.
                KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Done, autoCorrectEnabled = false),
                KeyboardActions(onDone = { done() }),
            )
            Spacer(Modifier.height(21.1.dp))
            Row(Modifier.align(Alignment.End).padding(end = 13.4.dp), horizontalArrangement = Arrangement.spacedBy(20.5.dp)) {
                DialogButton("Cancel", enabled = true, onClick = onDismiss)
                DialogButton("Done", enabled = address.isNotBlank(), onClick = done)
            }
        }
    }
}

/**
 * The address a link keeps: a bare web address gets its scheme, so it opens wherever the page is
 * read; a path (another page, a file beside the page) and an address left as it was stay as written.
 */
internal fun fullAddress(typed: String, initial: String): String {
    val a = typed.trim()
    // A path into a folder (`assets/notes.txt`): its first part has no dot, as a web address's host has.
    val folder = a.contains('/') && !a.substringBefore('/').contains('.')
    val kept = a == initial.trim() || a.startsWith(".") || a.startsWith("/") || a.startsWith("#") || folder
    return if (kept || Regex("^[a-zA-Z][a-zA-Z0-9+.-]*:").containsMatchIn(a)) a else "https://$a"
}

/** A dialog's title, placed as the list dialogs place theirs. */
@Composable
internal fun DialogTitle(title: String) {
    val c = LocalChrome.current
    Box(Modifier.padding(horizontal = 24.dp).height(27.dp), contentAlignment = Alignment.CenterStart) {
        Text(
            title, fontSize = 20.sp, letterSpacing = 0.sp, fontWeight = FontWeight.Medium, color = dialogTitleColour(c), maxLines = 1,
            overflow = TextOverflow.Ellipsis, modifier = Modifier.offset(y = 1.dp),
        )
    }
}

@Composable
private fun FieldLabel(label: String) {
    val c = LocalChrome.current
    Box(Modifier.padding(start = 24.dp).height(20.dp), contentAlignment = Alignment.CenterStart) {
        Text(label, style = TextStyle(fontSize = 14.sp, color = dialogText(c)), modifier = Modifier.offset(y = 0.5.dp))
    }
}

/** A one-line field on a dialog: a grey line under it, thicker and in the accent while it has the caret. */
@Composable
private fun DialogField(value: String, onChange: (String) -> Unit, hint: String, focus: FocusRequester, keyboard: KeyboardOptions, actions: KeyboardActions, lines: Int = 1) {
    val c = LocalChrome.current
    var focused by remember { mutableStateOf(false) }
    val line = if (focused) c.accent else if (c.dark) Color(0xFFB9B9B9) else Color(0xFF666666)
    // Words already in the field are typed after: the caret starts at their end.
    var field by remember { mutableStateOf(TextFieldValue(value, TextRange(value.length))) }
    if (field.text != value) field = TextFieldValue(value, TextRange(value.length))
    BasicTextField(
        value = field,
        onValueChange = {
            field = it
            if (it.text != value) onChange(it.text)
        },
        singleLine = lines == 1,
        maxLines = lines,
        textStyle = TextStyle(fontSize = 16.sp, color = dialogText(c)),
        cursorBrush = SolidColor(c.accent),
        keyboardOptions = keyboard,
        keyboardActions = actions,
        modifier = Modifier.padding(horizontal = 28.dp).fillMaxWidth().heightIn(min = 36.dp)
            .focusRequester(focus)
            .onFocusChanged { focused = it.isFocused }
            .drawBehind {
                // The line's top stays put; with the caret it grows downwards.
                val top = size.height - 2.dp.toPx()
                drawRect(line, Offset(0f, top), Size(size.width, (if (focused) 2.dp else 1.dp).toPx()))
            },
        decorationBox = { inner ->
            Box(Modifier.fillMaxWidth().heightIn(min = 36.dp).padding(vertical = if (lines == 1) 0.dp else 8.dp).offset(y = 0.5.dp), contentAlignment = Alignment.CenterStart) {
                if (value.isEmpty()) Text(hint, style = TextStyle(fontSize = 16.sp, color = c.muted))
                inner()
            }
        },
    )
}

@Composable
private fun DialogButton(label: String, enabled: Boolean, onClick: () -> Unit) {
    val c = LocalChrome.current
    Box(
        Modifier.height(36.dp).clickable(enabled = enabled, role = Role.Button, onClick = onClick).padding(horizontal = 8.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            label.uppercase(),
            style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.Medium, letterSpacing = 0.1.sp, color = if (enabled) c.accent else c.muted),
            modifier = Modifier.offset(y = 0.5.dp),
        )
    }
}

/** A dialog title's colour: a soft grey in the dark, black in the light. */
internal fun dialogTitleColour(c: Chrome): Color = if (c.dark) Color(0xFFC8C6C4) else Color.Black

/** The colour of a dialog's labels and of the words typed in it. */
private fun dialogText(c: Chrome): Color = if (c.dark) Color(0xFFE1E1E1) else Color(0xFF212121)

/**
 * A chosen picture's bar: Open, Cut, Copy, Delete, Alt Text and Rotate Image. A chosen file's
 * bar: Open, Printout (or Remove Printout), Cut, Copy, Delete and Alt Text. Cut and Copy put
 * the picture or file itself on the clipboard, for other apps to paste.
 */
@Composable
internal fun PictureBarMenu(vm: AppViewModel, ed: PageEditor, bar: PageEditor.PictureBar, onAltText: (Int) -> Unit) {
    val context = LocalContext.current
    val chosen = ed.blocks.getOrNull(bar.index)
    val card = chosen?.fileCard
    val block = chosen?.takeIf { it.kind == "image" }
    if (block == null && card == null) {
        LaunchedEffect(bar) { ed.pictureBar = null }
        return
    }
    val clipboard = remember { context.getSystemService(ClipboardManager::class.java) }
    fun copied(clip: ClipData?, what: String): Boolean {
        val done = clip != null && clipboard != null && runCatching { clipboard.setPrimaryClip(clip) }.isSuccess
        if (!done) vm.message = "That $what could not be copied."
        return done
    }
    // Cut takes the picture or file off the page only once it is on the clipboard.
    fun cut(onClipboard: Boolean) {
        if (onClipboard) {
            ed.deletePicture(bar.index)
            vm.edited()
        }
        ed.pictureBar = null
    }
    if (card != null) {
        val copyFile = { copied(pictureClip(context, ed.doc.path, card.src, "File"), "file") }
        val printed = !ed.printoutPages(bar.index).isEmpty()
        val items = buildList {
            // The page opens it, so the bar going away doesn't stop it half way.
            add("Open" to { ed.pictureBar = null; ed.openRequest = card.src })
            if (card.printable) {
                if (printed) {
                    add("Remove Printout" to { ed.removePrintout(bar.index); vm.edited() })
                } else {
                    add("Printout" to { ed.pictureBar = null; vm.printOut(bar.index) })
                }
            }
            add("Cut" to { cut(copyFile()) })
            add("Copy" to { copyFile(); ed.pictureBar = null })
            add("Delete" to { ed.deletePicture(bar.index); vm.edited() })
            add("Alt Text" to { ed.pictureBar = null; onAltText(bar.index) })
        }
        MenuBar(bar.bounds, items)
        return
    }
    if (block == null) return
    val copy = { copied(pictureClip(context, ed.doc.path, block.src), "picture") }
    val items = listOf(
        "Open" to { ed.pictureBar = null; ed.openRequest = block.src },
        "Cut" to { cut(copy()) },
        "Copy" to { copy(); ed.pictureBar = null },
        "Delete" to { ed.deletePicture(bar.index); vm.edited() },
        "Alt Text" to { ed.pictureBar = null; onAltText(bar.index) },
        // Not in every note app's bar; kept last.
        "Rotate Image" to { vm.rotatePicture(bar.index) },
    )
    MenuBar(bar.bounds, items)
}

/**
 * The file [src] names in the page folder [pageDir], or null when it isn't a file inside that
 * folder (a name that climbs out of it, or into a folder beside it with a longer name, is refused).
 */
internal fun pageFile(pageDir: String, src: String): File? = runCatching {
    val root = File(pageDir).canonicalFile
    File(root, src).canonicalFile.takeIf { it.path.startsWith(root.path + File.separator) && it.isFile }
}.getOrNull()

/** The picture (or other) file [src] of the page in [pageDir] as a clip other apps can paste; null when it isn't in the page's folder. */
internal fun pictureClip(context: Context, pageDir: String, src: String, label: String = "Picture"): ClipData? = runCatching {
    val root = File(pageDir).canonicalFile
    val file = File(root, src).canonicalFile
    if (!file.path.startsWith(root.path + File.separator) || !file.isFile) return null
    val uri = FileProvider.getUriForFile(context, "${context.packageName}.files", file)
    ClipData.newUri(context.contentResolver, label, uri)
}.getOrNull()

/**
 * A tap on a file: it is opened only when asked twice, as a file can come from anywhere (an
 * app that opens it may run what is in it).
 */
@Composable
internal fun OpenFileDialog(name: String, onOpen: () -> Unit, onDismiss: () -> Unit) {
    val c = LocalChrome.current
    val screen = LocalConfiguration.current.screenWidthDp.dp
    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Column(
            Modifier.width(minOf(389.dp, screen - 32.dp))
                .background(if (c.dark) Color(0xFF141414) else Color.White, RoundedCornerShape(2.dp))
                .padding(top = 24.dp, bottom = 13.5.dp),
        ) {
            DialogTitle("Open this file?")
            Spacer(Modifier.height(10.dp))
            Text(
                "\"$name\" will open in another app. Open files only from people and places you trust.",
                color = if (c.dark) Color(0xFFB4B4B4) else Color(0xFF616161),
                fontSize = 16.sp,
                lineHeight = 22.sp,
                modifier = Modifier.padding(horizontal = 24.dp),
            )
            Spacer(Modifier.height(28.dp))
            Row(Modifier.align(Alignment.End).padding(end = 13.4.dp), horizontalArrangement = Arrangement.spacedBy(20.5.dp)) {
                DialogButton("Cancel", enabled = true, onClick = onDismiss)
                DialogButton("Open", enabled = true) {
                    onDismiss()
                    onOpen()
                }
            }
        }
    }
}

/** Alt Text on a picture: words that say what it shows, for screen readers and when it can't be drawn. */
@Composable
internal fun AltTextDialog(initial: String, onDone: (String) -> Unit, onDismiss: () -> Unit) {
    val c = LocalChrome.current
    var text by remember { mutableStateOf(initial) }
    val field = remember { FocusRequester() }
    val done = {
        onDone(text.trim())
        onDismiss()
    }
    LaunchedEffect(Unit) { runCatching { field.requestFocus() } }
    val screen = LocalConfiguration.current.screenWidthDp.dp
    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Column(
            Modifier.width(minOf(288.dp, screen - 32.dp))
                .background(if (c.dark) Color(0xFF141414) else Color.White, RoundedCornerShape(2.dp))
                .padding(top = 24.dp, bottom = 13.5.dp),
        ) {
            DialogTitle("Alt Text")
            Spacer(Modifier.height(15.4.dp))
            FieldLabel("Description")
            Spacer(Modifier.height(4.9.dp))
            DialogField(text, { text = it }, "Description", field, KeyboardOptions(capitalization = KeyboardCapitalization.Sentences), KeyboardActions(), lines = 3)
            Spacer(Modifier.height(21.1.dp))
            Row(Modifier.align(Alignment.End).padding(end = 13.4.dp), horizontalArrangement = Arrangement.spacedBy(20.5.dp)) {
                DialogButton("Cancel", enabled = true, onClick = onDismiss)
                DialogButton("Done", enabled = true, onClick = done)
            }
        }
    }
}
