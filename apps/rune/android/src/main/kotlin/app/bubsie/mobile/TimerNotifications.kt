package app.bubsie.mobile

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.edit
import org.json.JSONObject

private const val CHANNEL = "ongoing_care_timers"
private fun Context.dismissals() = getSharedPreferences("dismissed-timers", Context.MODE_PRIVATE)

// Android may deliver this after the process has died or a new segment has started.
class TimerDismissal : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val segment = intent.action ?: return
        context.dismissals().edit { putBoolean(segment, true) }
    }
}

internal class TimerNotifications(
    private val app: Context,
    private val canPromote: () -> Boolean = { NotificationManagerCompat.from(app).canPostPromotedNotifications() }
) {
    private val manager = app.getSystemService(NotificationManager::class.java)

    fun createChannel() {
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, "Care timers", NotificationManager.IMPORTANCE_DEFAULT)
                .apply { setSound(null, null) }
        )
    }

    private val channelImportance: Int
        get() = if (manager.areNotificationsEnabled()) {
            manager.getNotificationChannel(CHANNEL)?.importance ?: NotificationManager.IMPORTANCE_NONE
        } else NotificationManager.IMPORTANCE_NONE

    val enabled: Boolean
        get() = channelImportance != NotificationManager.IMPORTANCE_NONE

    private fun visibleTimers(timers: JSONObject): Map<String, JSONObject> {
        // The tag is stable per baby and kind. The finish command identifies just this segment.
        val dismissals = app.dismissals()
        val stale = dismissals.all.keys.toMutableSet()
        val visible = mutableMapOf<String, JSONObject>()
        for (tag in timers.keys()) {
            val event = timers.getJSONObject(tag)
            if (!stale.remove(event.getString("finish"))) visible[tag] = event
        }
        if (stale.isNotEmpty()) dismissals.edit { stale.forEach { remove(it) } }
        return visible
    }

    fun render(state: JSONObject, redact: Boolean) {
        val timers = state.optJSONObject("timers") ?: JSONObject()
        val visible = visibleTimers(timers)
        val importance = channelImportance
        for (posted in manager.activeNotifications) {
            if (posted.notification.channelId == CHANNEL &&
                (posted.tag !in visible || importance == NotificationManager.IMPORTANCE_NONE)
            ) {
                manager.cancel(posted.tag, posted.id)
            }
        }
        if (visible.isEmpty() || importance == NotificationManager.IMPORTANCE_NONE) return
        val details = state.optBoolean("lockScreenDetails")
        // The timer channel starts quiet, but Android lets the user add sound or vibration.
        val silent = state.optJSONObject("reminders")?.optBoolean("silent") == true
        val ambiguous = state.optBoolean("multiple") || timers.length() > 1
        val allowLive = importance > NotificationManager.IMPORTANCE_MIN && canPromote()
        for ((tag, event) in visible) {
            val hidden = builder(event, actions = !ambiguous, silent).setContentTitle("Bubsie timer")
            if (ambiguous) hidden.setContentText("Unlock to manage timers")
            val publicVersion = hidden.build()
            val timer = if (redact && !details) publicVersion
                else notification(event, publicVersion, details, allowLive, silent)
            manager.notify(tag, 1, timer)
        }
    }

    private fun builder(event: JSONObject, actions: Boolean, silent: Boolean): NotificationCompat.Builder {
        val open = PendingIntent.getActivity(app, 0, Intent(app, BubsieActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val builder = NotificationCompat.Builder(app, CHANNEL)
            .setSmallIcon(R.drawable.ic_timer)
            .setCategory(if (Build.VERSION.SDK_INT >= 31) Notification.CATEGORY_STOPWATCH else Notification.CATEGORY_STATUS)
            .setContentIntent(open)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setSilent(silent)
            .setWhen(0)
            .setShowWhen(false)
        if (!actions) return builder
        fun action(key: String, label: String) {
            builder.addAction(0, label, broadcast(TimerReceiver::class.java, event.getString(key)))
        }
        action("finish", "Finish")
        action("toggle", if (event.isNull("elapsed")) "Pause" else "Resume")
        if (!event.isNull("switch")) action("switch", "Switch sides")
        return builder
    }

    private fun notification(
        event: JSONObject, publicVersion: Notification, details: Boolean, allowLive: Boolean, silent: Boolean
    ): Notification {
        val side = event.string("side")?.let { " · $it" }.orEmpty()
        val builder = builder(event, actions = true, silent)
            .setContentTitle(event.getString("baby") + " · " + event.getString("title") + side)
            .setVisibility(if (details) NotificationCompat.VISIBILITY_PUBLIC else NotificationCompat.VISIBILITY_PRIVATE)
            .setPublicVersion(publicVersion)
        event.string("elapsed")?.let { return builder.setContentText("Paused · $it").build() }
        builder.setWhen(event.getLong("start")).setShowWhen(true).setUsesChronometer(true)
        if (allowLive && event.optBoolean("liveUpdate")) {
            builder.setRequestPromotedOngoing(true)
                .setDeleteIntent(broadcast(TimerDismissal::class.java, event.getString("finish")))
            // Chip text overrides the chronometer even if Android locks before we redraw.
            if (!details) builder.setShortCriticalText("Timer")
        }
        return builder.build()
    }

    private fun broadcast(receiver: Class<out BroadcastReceiver>, command: String) =
        PendingIntent.getBroadcast(app, 0, Intent(app, receiver).setAction(command), PendingIntent.FLAG_IMMUTABLE)
}
