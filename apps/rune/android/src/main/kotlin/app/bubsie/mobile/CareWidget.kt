package app.bubsie.mobile

import android.app.Activity
import android.app.KeyguardManager
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.appwidget.AppWidgetProviderInfo
import android.content.BroadcastReceiver
import android.content.IntentFilter
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.os.SystemClock
import android.view.View
import android.widget.RemoteViews
import org.json.JSONObject
import java.util.UUID
import java.util.concurrent.atomic.AtomicReference

private val pending = AtomicReference<String?>()
private fun Context.store() = getSharedPreferences("care-widget", Context.MODE_PRIVATE)
private fun Context.locked() = getSystemService(KeyguardManager::class.java).isKeyguardLocked

class WidgetAction : Activity() {
    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        val data = intent.data
        val prefs = store()
        if (state == null && !locked() && data != null && data.host == prefs.getString("generation", "")) {
            val scope = JSONObject(prefs.getString("snapshot", "{}")!!).optString("scope")
            pending.compareAndSet(null, "${data.lastPathSegment}\n$scope")
        }
        startActivity(Intent(this, BubsieActivity::class.java))
        finish()
    }
}

class CareWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        for (id in ids) render(context, manager, id)
    }

    override fun onAppWidgetOptionsChanged(context: Context, manager: AppWidgetManager, id: Int, options: Bundle) {
        render(context, manager, id)
    }

    companion object {
        private var listening = false

        @Synchronized
        fun observe(context: Context) {
            if (listening) return
            val receiver = object : BroadcastReceiver() {
                override fun onReceive(context: Context, intent: Intent) {
                    refresh(context, intent.action == Intent.ACTION_SCREEN_OFF)
                }
            }
            context.applicationContext.registerReceiver(receiver, IntentFilter().apply {
                addAction(Intent.ACTION_SCREEN_OFF)
                addAction(Intent.ACTION_USER_PRESENT)
                addAction(Intent.ACTION_SCREEN_ON)
            })
            listening = true
        }

        fun refresh(context: Context, hide: Boolean = false) {
            val manager = AppWidgetManager.getInstance(context)
            for (id in manager.getAppWidgetIds(ComponentName(context, CareWidget::class.java))) {
                render(context, manager, id, hide)
            }
        }

        fun exchange(context: Context, snapshot: String): String? {
            val prefs = context.store()
            val value = snapshot.takeIf { it.startsWith("{") } ?: "{}"
            if (prefs.getString("snapshot", null) != value) {
                val generation = UUID.randomUUID().toString()
                prefs.edit().putString("snapshot", value).putString("generation", generation).apply()
                refresh(context)
            }
            return pending.getAndSet(null)?.takeUnless { context.locked() }
        }

        private fun render(context: Context, manager: AppWidgetManager, id: Int, hide: Boolean = false) {
            observe(context)
            val prefs = context.store()
            val snapshot = JSONObject(prefs.getString("snapshot", "{}")!!)
            val category = manager.getAppWidgetOptions(id).getInt(AppWidgetManager.OPTION_APPWIDGET_HOST_CATEGORY)
            val privateMode = hide || category != AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN || context.locked()
            val views = RemoteViews(context.packageName, R.layout.care_widget)
            val open = PendingIntent.getActivity(context, 0, Intent(context, BubsieActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
            views.setOnClickPendingIntent(R.id.panel, open)
            views.setTextViewText(R.id.baby, "")
            views.setTextViewText(R.id.feed, context.getString(R.string.widget_private))
            views.setTextViewText(R.id.diaper, "")
            views.setTextViewText(R.id.sleep, "")
            views.setTextViewText(R.id.nap, context.getString(R.string.widget_nap))
            views.setViewVisibility(R.id.start, View.VISIBLE)
            views.setViewVisibility(R.id.actions, View.GONE)
            views.setViewVisibility(R.id.timer, View.GONE)
            views.setChronometer(R.id.timer, 0, null, false)
            if (snapshot.has("scope")) {
                val generation = prefs.getString("generation", "")
                fun button(view: Int, action: String) {
                    val intent = Intent(context, WidgetAction::class.java)
                        .setData(Uri.parse("bubsie-widget://$generation/$action"))
                    views.setOnClickPendingIntent(view, PendingIntent.getActivity(context, 0, intent, PendingIntent.FLAG_IMMUTABLE))
                }
                views.setViewVisibility(R.id.actions, View.VISIBLE)
                button(R.id.change, "diaper")
                button(R.id.start, "feed")
                val sleeping = snapshot.getBoolean("sleeping")
                button(R.id.nap, if (sleeping) "wake" else "sleep")
                if (!privateMode) {
                    views.setTextViewText(R.id.baby, snapshot.getString("name"))
                    views.setTextViewText(R.id.feed, context.getString(R.string.widget_feed, snapshot.getString("feed")))
                    views.setTextViewText(R.id.diaper, context.getString(R.string.widget_diaper, snapshot.getString("diaper")))
                    views.setTextViewText(R.id.sleep, context.getString(R.string.widget_sleep, snapshot.getString("sleep")))
                    if (sleeping) views.setTextViewText(R.id.nap, context.getString(R.string.widget_stop))
                    if (snapshot.getBoolean("feeding")) views.setViewVisibility(R.id.start, View.GONE)
                    if (!snapshot.isNull("started")) {
                        val elapsed = System.currentTimeMillis() - snapshot.getLong("started")
                        views.setViewVisibility(R.id.timer, View.VISIBLE)
                        views.setChronometer(R.id.timer, SystemClock.elapsedRealtime() - elapsed, snapshot.getString("timer") + "  %s", true)
                    }
                }
            }
            manager.updateAppWidget(id, views)
        }
    }
}
