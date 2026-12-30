package app.bubsie.mobile

import android.app.Activity
import android.app.KeyguardManager
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.appwidget.AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.Uri
import android.os.Bundle
import android.os.SystemClock
import android.view.View
import android.widget.RemoteViews
import android.widget.Toast
import org.json.JSONObject
import java.util.TimeZone
import java.util.UUID

internal fun Context.store() = getSharedPreferences("care-widget", Context.MODE_PRIVATE)
internal fun Context.locked() = getSystemService(KeyguardManager::class.java).isKeyguardLocked

/** A saved copy from another time zone, or from before Bubsie was updated, has to be made again. */
internal fun Context.edition() = "${TimeZone.getDefault().id} ${packageManager.getPackageInfo(packageName, 0).lastUpdateTime}"

class WidgetAction : Activity() {
    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        if (state == null) intent.data?.let { CareWidget.accept(this, it) }
        startActivity(Intent(this, BubsieActivity::class.java))
        finish()
    }
}

class CareWidget : AppWidgetProvider() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action == REFRESH) {
            refresh(context)
            return
        }
        super.onReceive(context, intent)
    }

    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        for (id in ids) render(context, manager, id)
    }

    override fun onAppWidgetOptionsChanged(context: Context, manager: AppWidgetManager, id: Int, options: Bundle) {
        render(context, manager, id)
    }

    companion object {
        private const val REFRESH = "app.bubsie.mobile.REFRESH_WIDGET"
        private var listening = false
        private val commands = WidgetCommands()

        @Synchronized
        fun accept(context: Context, data: Uri) {
            val prefs = context.store()
            if (context.locked()) return
            if (data.host != prefs.getString("generation", "")) {
                Toast.makeText(context, R.string.widget_changed, Toast.LENGTH_SHORT).show()
                refresh(context)
                return
            }
            observe(context)
            val scope = JSONObject(prefs.getString("snapshot", "{}")!!).optString("scope")
            commands.offer(data.lastPathSegment ?: return, scope, SystemClock.elapsedRealtime())
        }

        @Synchronized
        fun observe(context: Context) {
            if (listening) return
            val receiver = object : BroadcastReceiver() {
                override fun onReceive(context: Context, intent: Intent) {
                    val hide = intent.action == Intent.ACTION_SCREEN_OFF
                    if (hide) commands.clear()
                    refresh(context, hide)
                    HomeWidgets.refresh(context, hide)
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

        @Synchronized
        fun exchange(context: Context, snapshot: String, resumed: Boolean): String? {
            val prefs = context.store()
            val value = snapshot.takeIf { it.startsWith("{") } ?: "{}"
            if (prefs.getString("snapshot", null) != value) {
                val oldScope = JSONObject(prefs.getString("snapshot", "{}")!!).optString("scope")
                val scope = JSONObject(value).optString("scope")
                if (oldScope != scope) commands.invalidate()
                val generation = if (oldScope == scope) {
                    prefs.getString("generation", null) ?: UUID.randomUUID().toString()
                } else UUID.randomUUID().toString()
                prefs.edit().putString("snapshot", value).putString("generation", generation)
                    .putString("edition", context.edition())
                    .putLong("observed", System.currentTimeMillis()).apply()
                refresh(context)
                HomeWidgets.refreshSoon(context)
            }
            return commands.take(context.locked(), SystemClock.elapsedRealtime(), resumed)
        }

        @Synchronized
        private fun render(context: Context, manager: AppWidgetManager, id: Int, hide: Boolean = false) {
            observe(context)
            val prefs = context.store()
            val snapshot = JSONObject(prefs.getString("snapshot", "{}")!!)
            val category = manager.getAppWidgetOptions(id).getInt(AppWidgetManager.OPTION_APPWIDGET_HOST_CATEGORY)
            val views = buildViews(
                context, snapshot, prefs.getString("generation", "").orEmpty(),
                prefs.getLong("observed", 0), category, hide || context.locked()
            )
            manager.updateAppWidget(id, views)
        }

        internal fun buildViews(
            context: Context, snapshot: JSONObject, generation: String,
            observed: Long, category: Int, locked: Boolean
        ): RemoteViews {
            val showDetails = WidgetPolicy.showDetails(category, locked)
            val views = RemoteViews(context.packageName, R.layout.care_widget)
            val recover = locked && category == WIDGET_CATEGORY_HOME_SCREEN && snapshot.has("scope")
            val tap = if (recover) {
                PendingIntent.getBroadcast(
                    context, 0, Intent(context, CareWidget::class.java).setAction(REFRESH),
                    PendingIntent.FLAG_IMMUTABLE
                )
            } else {
                PendingIntent.getActivity(
                    context, 0, Intent(context, BubsieActivity::class.java),
                    PendingIntent.FLAG_IMMUTABLE
                )
            }
            val prompt = when {
                recover -> R.string.widget_refresh
                showDetails -> R.string.widget_open
                else -> R.string.widget_private
            }
            views.setOnClickPendingIntent(R.id.panel, tap)
            views.setTextViewText(R.id.baby, "")
            views.setTextViewText(R.id.feed, context.getString(prompt))
            views.setTextViewText(R.id.diaper, "")
            views.setTextViewText(R.id.sleep, "")
            views.setTextViewText(R.id.nap, context.getString(R.string.widget_nap))
            views.setViewVisibility(R.id.start, View.VISIBLE)
            views.setViewVisibility(R.id.actions, View.GONE)
            views.setViewVisibility(R.id.timer, View.GONE)
            views.setChronometer(R.id.timer, 0, null, false)
            // Stopping a reused Chronometer leaves its last formatted text in the host.
            views.setTextViewText(R.id.timer, "")
            for (button in listOf(R.id.change, R.id.start, R.id.nap)) {
                views.setOnClickPendingIntent(button, null)
            }
            if (snapshot.has("scope") && showDetails) {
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
                views.setTextViewText(R.id.baby, snapshot.getString("name"))
                views.setTextViewText(R.id.feed, context.getString(R.string.widget_feed, snapshot.getString("feed")))
                views.setTextViewText(R.id.diaper, context.getString(R.string.widget_diaper, snapshot.getString("diaper")))
                views.setTextViewText(R.id.sleep, context.getString(R.string.widget_sleep, snapshot.getString("sleep"), snapshot.optString("observed", "—")))
                if (sleeping) views.setTextViewText(R.id.nap, context.getString(R.string.widget_stop))
                if (snapshot.getBoolean("feeding")) views.setViewVisibility(R.id.start, View.GONE)
                val now = System.currentTimeMillis()
                val started = snapshot.optLong("started")
                if (WidgetPolicy.showTimer(started, observed, now)) {
                    val elapsed = now - started
                    views.setViewVisibility(R.id.timer, View.VISIBLE)
                    val format = snapshot.getString("timer") + "  %s"
                    views.setString(R.id.timer, "setFormat", format)
                    views.setChronometer(R.id.timer, SystemClock.elapsedRealtime() - elapsed, format, true)
                }
            }
            return views
        }
    }
}
