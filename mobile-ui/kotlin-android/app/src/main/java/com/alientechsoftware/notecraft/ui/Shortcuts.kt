package com.alientechsoftware.notecraft.ui

import android.content.Context
import android.content.Intent
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.drawable.IconCompat
import com.alientechsoftware.notecraft.MainActivity
import com.alientechsoftware.notecraft.R
import com.alientechsoftware.notecraft.engine.TreeNode
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64

/** The extra a home-screen shortcut carries: the path of the page or section it opens. */
const val EXTRA_OPEN = "com.alientechsoftware.notecraft.OPEN"

/**
 * The extra carrying this install's shortcut token.
 *
 * MainActivity is exported (the launcher and `notecraft:` links need it), so any app can send
 * it a QUICK_* action or an [EXTRA_OPEN] path. Those two are only for this app's own shortcuts
 * and widgets, so the intents made for them carry a token no other app can guess, and
 * MainActivity ignores a quick note or an open path that arrives without it. A `notecraft:`
 * link is meant for other apps and carries no token.
 */
const val EXTRA_SHORTCUT_TOKEN = "com.alientechsoftware.notecraft.SHORTCUT_TOKEN"

// Its own preferences file, kept out of backup and device transfer (res/xml/backup_rules.xml
// and data_extraction_rules.xml): a restored install mints a fresh token instead of reviving
// the old one, and its shortcuts are published again on the first launch.
private const val TOKEN_PREFS = "notecraft-shortcuts"
private const val TOKEN_KEY = "shortcut-token"

// 256 random bits, base64url without padding: 43 characters.
private const val TOKEN_BYTES = 32
private const val TOKEN_LENGTH = 43

private val tokenLock = Any()

/** A fresh shortcut token: [TOKEN_BYTES] random bytes, base64url without padding. */
internal fun newShortcutToken(random: SecureRandom = SecureRandom()): String {
    val bytes = ByteArray(TOKEN_BYTES).also(random::nextBytes)
    return Base64.getUrlEncoder().withoutPadding().encodeToString(bytes)
}

/** Whether [token] has the shape [newShortcutToken] makes; anything else is not kept or trusted. */
internal fun isWellFormedShortcutToken(token: String?): Boolean =
    token != null && token.length == TOKEN_LENGTH && token.all { it.isLetterOrDigit() || it == '-' || it == '_' }

/**
 * Whether [supplied] is this install's [expected] token. Compared in constant time: both sides
 * are hashed first, so the comparison runs over same-length digests whatever was supplied.
 * Fails closed when either side is missing or the kept token is not well formed.
 */
internal fun tokenMatches(expected: String?, supplied: String?): Boolean {
    if (!isWellFormedShortcutToken(expected) || supplied == null) return false
    val digest = MessageDigest.getInstance("SHA-256")
    return MessageDigest.isEqual(
        digest.digest(expected!!.toByteArray(Charsets.UTF_8)),
        digest.digest(supplied.toByteArray(Charsets.UTF_8)),
    )
}

/**
 * This install's shortcut token, minted and kept on first use. Null when it could not be kept:
 * the caller then hands out no shortcut, rather than one MainActivity would refuse.
 */
private fun shortcutToken(context: Context): String? = synchronized(tokenLock) {
    val prefs = context.getSharedPreferences(TOKEN_PREFS, Context.MODE_PRIVATE)
    runCatching { prefs.getString(TOKEN_KEY, null) }.getOrNull()
        ?.takeIf(::isWellFormedShortcutToken)
        ?.let { return@synchronized it }
    val token = newShortcutToken()
    // commit, not apply: the token must be on disk before an intent carrying it leaves the app
    // (a shortcut or a widget), or the process being stopped would mint a different one and
    // strand every shortcut already handed out.
    if (prefs.edit().putString(TOKEN_KEY, token).commit()) token else null
}

/**
 * Adds this install's token to an intent made for a shortcut or a widget. False when the token
 * could not be kept, so the caller does not hand out a shortcut that will be refused.
 */
internal fun Intent.withShortcutToken(context: Context): Boolean {
    val token = shortcutToken(context) ?: return false
    putExtra(EXTRA_SHORTCUT_TOKEN, token)
    return true
}

/** Whether [intent] carries this install's shortcut token, as the app's own shortcuts do. */
internal fun hasValidShortcutToken(context: Context, intent: Intent): Boolean =
    tokenMatches(shortcutToken(context), intent.getStringExtra(EXTRA_SHORTCUT_TOKEN))

/**
 * Add to Home screen: asks the launcher to pin a shortcut that opens [node], a page or a
 * section. False when the launcher takes no pinned shortcuts.
 */
fun pinToHome(context: Context, node: TreeNode): Boolean {
    if (!ShortcutManagerCompat.isRequestPinShortcutSupported(context)) return false
    val name = node.title.ifBlank { if (node.isPage) "Untitled page" else "Section" }
    val open = Intent(context, MainActivity::class.java)
        .setAction(Intent.ACTION_VIEW)
        .putExtra(EXTRA_OPEN, node.path)
        // The window already open takes it (onNewIntent), so the page on it is saved as it is left.
        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    if (!open.withShortcutToken(context)) return false
    val shortcut = ShortcutInfoCompat.Builder(context, "open:${node.path}")
        .setShortLabel(name.take(24))
        .setLongLabel(name.take(48))
        .setIcon(IconCompat.createWithResource(context, R.mipmap.ic_launcher))
        .setIntent(open)
        .build()
    return ShortcutManagerCompat.requestPinShortcut(context, shortcut, null)
}

/** What an app-icon shortcut starts: a page to write on, a to-do list, a photo or a recording. */
enum class QuickNote(val label: String, val longLabel: String, val icon: Int) {
    Note("Note", "New page", R.drawable.quick_note),
    ToDo("List", "New to-do list", R.drawable.quick_list),
    Photo("Photo", "New page with a photo", R.drawable.quick_photo),
    Audio("Audio", "New page with a recording", R.drawable.quick_audio),
}

/** The action of the app-icon shortcut for a [QuickNote], by its name. */
private const val QUICK = "com.alientechsoftware.notecraft.action.QUICK_"

/**
 * The app icon's shortcuts (a long press on it), each a new page in the default section. Set
 * from code rather than a resource file, so a debug build's shortcuts open the debug build.
 */
fun publishQuickNotes(context: Context) {
    val shortcuts = QuickNote.entries.mapIndexed { rank, kind ->
        ShortcutInfoCompat.Builder(context, "quick-${kind.name.lowercase()}")
            .setShortLabel(kind.label)
            .setLongLabel(kind.longLabel)
            .setIcon(IconCompat.createWithResource(context, kind.icon))
            .setIntent(quickIntent(context, kind))
            .setRank(rank)
            .build()
    }
    // The launcher may limit how often they are set; the ones it has are kept then.
    runCatching { ShortcutManagerCompat.setDynamicShortcuts(context, shortcuts) }
}

/**
 * What opens the app for a new [kind] of note, from the app icon or the quick-capture widget.
 * Carries the shortcut token; without one kept, it only opens the app.
 */
fun quickIntent(context: Context, kind: QuickNote): Intent =
    Intent(context, MainActivity::class.java)
        .setAction(QUICK + kind.name.uppercase())
        .also { it.withShortcutToken(context) }

/** The quick note an intent's [action] asks for, when it is one of the app icon's shortcuts. */
fun quickNoteFor(action: String?): QuickNote? = QuickNote.entries.firstOrNull { action == QUICK + it.name.uppercase() }
