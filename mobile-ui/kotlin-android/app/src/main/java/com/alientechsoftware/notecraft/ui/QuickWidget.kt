package com.alientechsoftware.notecraft.ui

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.Context
import android.content.Intent
import android.widget.RemoteViews
import com.alientechsoftware.notecraft.R

/**
 * The quick-capture widget: a row of four buttons on the home screen, each a new page in the
 * default section ready for words, a to-do, a photo or a recording, as the app icon's shortcuts.
 */
class QuickWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        val views = RemoteViews(context.packageName, R.layout.quick_widget)
        val buttons = mapOf(
            QuickNote.Note to R.id.quick_note,
            QuickNote.ToDo to R.id.quick_list,
            QuickNote.Photo to R.id.quick_photo,
            QuickNote.Audio to R.id.quick_audio,
        )
        for ((kind, id) in buttons) {
            val open = quickIntent(context, kind).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            views.setOnClickPendingIntent(id, PendingIntent.getActivity(context, kind.ordinal, open, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT))
        }
        manager.updateAppWidget(ids, views)
    }
}
