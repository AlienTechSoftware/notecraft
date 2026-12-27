package com.alientechsoftware.notecraft.ui

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.widget.RemoteViews
import android.widget.RemoteViewsService
import com.alientechsoftware.notecraft.MainActivity
import com.alientechsoftware.notecraft.R
import org.json.JSONArray
import org.json.JSONObject

/** A page in the recent-pages widget: what it opens, its title and where it lives. */
data class WidgetPage(val path: String, val title: String, val place: String)

/**
 * The recent-pages widget: the pages opened lately, newest first, each opening where it is, with
 * a button for a new page. The app keeps the list for it ([store]); the widget never reads the
 * notebooks itself.
 */
class RecentWidget : AppWidgetProvider() {
    // A list widget's rows come from a RemoteViewsService on every Android this app runs on
    // (8.0 and later); its newer replacement needs Android 12.
    @Suppress("DEPRECATION")
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        for (id in ids) manager.updateAppWidget(id, views(context, id))
        manager.notifyAppWidgetViewDataChanged(ids, R.id.recent_list)
    }

    companion object {
        private const val PREFS = "notecraft-widget"
        private const val KEY = "recent"

        /** Keeps [pages] for the widget and has it redrawn, when they changed. */
        @Suppress("DEPRECATION")
        fun store(context: Context, pages: List<WidgetPage>) {
            val json = JSONArray(pages.map { JSONObject().put("path", it.path).put("title", it.title).put("place", it.place) }).toString()
            val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            if (prefs.getString(KEY, null) == json) return
            prefs.edit().putString(KEY, json).apply()
            val manager = AppWidgetManager.getInstance(context) ?: return
            val ids = runCatching { manager.getAppWidgetIds(ComponentName(context, RecentWidget::class.java)) }.getOrNull() ?: return
            if (ids.isNotEmpty()) manager.notifyAppWidgetViewDataChanged(ids, R.id.recent_list)
        }

        /** The pages last kept for the widget. */
        fun read(context: Context): List<WidgetPage> = parse(context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY, null))

        /** The kept list, read back; anything unreadable is left out. */
        internal fun parse(json: String?): List<WidgetPage> = runCatching {
            val a = JSONArray(json ?: return emptyList())
            (0 until a.length()).mapNotNull { i ->
                val o = a.optJSONObject(i) ?: return@mapNotNull null
                val path = o.optString("path").takeIf { it.isNotEmpty() } ?: return@mapNotNull null
                WidgetPage(path, o.optString("title").ifBlank { "Untitled page" }, o.optString("place"))
            }
        }.getOrDefault(emptyList())

        private fun views(context: Context, id: Int): RemoteViews {
            val v = RemoteViews(context.packageName, R.layout.recent_widget)
            // One adapter per widget: the id in the intent's data keeps them apart.
            val service = Intent(context, RecentWidgetService::class.java).putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id)
            service.data = Uri.parse(service.toUri(Intent.URI_INTENT_SCHEME))
            @Suppress("DEPRECATION")
            v.setRemoteAdapter(R.id.recent_list, service)
            v.setEmptyView(R.id.recent_list, R.id.recent_empty)
            // Each row fills in the page it opens (EXTRA_OPEN), as a home-screen shortcut does.
            // The token rides in the template, so a row's fill-in only adds the path and
            // MainActivity can tell the widget's open from another app's.
            val open = Intent(context, MainActivity::class.java).setAction(Intent.ACTION_VIEW).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            open.withShortcutToken(context)
            v.setPendingIntentTemplate(R.id.recent_list, PendingIntent.getActivity(context, 100, open, PendingIntent.FLAG_MUTABLE or PendingIntent.FLAG_UPDATE_CURRENT))
            val newPage = quickIntent(context, QuickNote.Note).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            v.setOnClickPendingIntent(R.id.recent_new, PendingIntent.getActivity(context, 101, newPage, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT))
            val app = Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            v.setOnClickPendingIntent(R.id.recent_title, PendingIntent.getActivity(context, 102, app, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT))
            return v
        }
    }
}

/** The recent-pages widget's rows. */
class RecentWidgetService : RemoteViewsService() {
    override fun onGetViewFactory(intent: Intent): RemoteViewsFactory = Rows(applicationContext)

    private class Rows(private val context: Context) : RemoteViewsFactory {
        private var pages = emptyList<WidgetPage>()

        override fun onCreate() = Unit

        override fun onDataSetChanged() {
            pages = RecentWidget.read(context)
        }

        override fun onDestroy() = Unit

        override fun getCount() = pages.size

        override fun getViewAt(position: Int): RemoteViews {
            val row = RemoteViews(context.packageName, R.layout.recent_widget_row)
            val page = pages.getOrNull(position) ?: return row
            row.setTextViewText(R.id.row_title, page.title)
            row.setTextViewText(R.id.row_place, page.place)
            row.setOnClickFillInIntent(R.id.row, Intent().putExtra(EXTRA_OPEN, page.path))
            return row
        }

        override fun getLoadingView(): RemoteViews? = null

        override fun getViewTypeCount() = 1

        // By place in the list: two paths can share a hash, and a row's id must be its own.
        override fun getItemId(position: Int) = position.toLong()

        override fun hasStableIds() = false
    }
}
