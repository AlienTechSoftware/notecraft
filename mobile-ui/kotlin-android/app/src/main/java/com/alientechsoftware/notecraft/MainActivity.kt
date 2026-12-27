package com.alientechsoftware.notecraft

import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.LaunchedEffect
import com.alientechsoftware.notecraft.ui.AppRoot
import com.alientechsoftware.notecraft.ui.AppViewModel
import com.alientechsoftware.notecraft.ui.EXTRA_OPEN
import com.alientechsoftware.notecraft.ui.NoteCraftTheme
import com.alientechsoftware.notecraft.ui.hasValidShortcutToken
import com.alientechsoftware.notecraft.ui.publishQuickNotes
import com.alientechsoftware.notecraft.ui.quickNoteFor

class MainActivity : ComponentActivity() {
    private val vm: AppViewModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        bars(dark = false)
        super.onCreate(savedInstanceState)
        if (savedInstanceState == null) {
            publishQuickNotes(this)
            intent?.let(::follow)
        } else {
            // Back after the system stopped the app: only a request not carried out yet is taken up.
            vm.resumePending()
        }
        setContent {
            val dark = when (vm.themeMode) {
                "light" -> false
                "dark" -> true
                else -> isSystemInDarkTheme()
            }
            LaunchedEffect(dark) { bars(dark) }
            NoteCraftTheme(dark = dark) { AppRoot(vm) }
        }
    }

    /** The status bar sits on the app's dark bar in both themes; the navigation bar follows the theme. */
    private fun bars(dark: Boolean) {
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
            navigationBarStyle = if (dark) SystemBarStyle.dark(Color.TRANSPARENT) else SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT),
        )
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        follow(intent)
    }

    /**
     * A home-screen shortcut names a page or a section to open; an app-icon shortcut asks for a
     * new note; a `notecraft:` link names a page.
     *
     * This activity is exported, so any app can send a QUICK_* action or an open path. Those
     * are followed only with this install's shortcut token, which only the app's own shortcuts
     * and widgets carry; without it the intent just opens the app. A `notecraft:` link is
     * meant to be tapped in another app, so it is followed as before, token or not.
     */
    private fun follow(intent: Intent) {
        val quick = quickNoteFor(intent.action)
        if ((quick != null || intent.hasExtra(EXTRA_OPEN)) && hasValidShortcutToken(this, intent)) {
            quick?.let(vm::quickNote)
            intent.getStringExtra(EXTRA_OPEN)?.let(vm::openFromShortcut)
        }
        intent.data?.takeIf { it.scheme.equals("notecraft", ignoreCase = true) }?.let { vm.openFromLink(it.toString()) }
    }

    override fun onResume() {
        super.onResume()
        vm.onResume()
    }

    override fun onPause() {
        // Everything typed is on disk before the app can be stopped.
        vm.onPause()
        super.onPause()
    }
}
