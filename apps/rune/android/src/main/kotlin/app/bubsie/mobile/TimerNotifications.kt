package app.bubsie.mobile

import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.text.format.DateFormat
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.edit
import org.json.JSONObject
import java.util.Date

private const val CHANNEL = "ongoing_care_timers"
private const val AREA = "care_timers_area"
private fun Context.pins() = getSharedPreferences("pinned-timers", Context.MODE_PRIVATE)
private fun Context.dismissals() = getSharedPreferences("dismissed-timers", Context.MODE_PRIVATE)

// Android may deliver this after the process has died or a new segment has started.
class TimerDismissal : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val segment = intent.action ?: return
        context.dismissals().edit { putBoolean(segment, true) }
    }
}

// The key includes server, account, baby, kind and interval. A late tap
// cannot pin the next interval, even if it is already running.
class TimerPin : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val segment = intent.action ?: return
        // An explicit Unpin overrides automatic pinning through every redraw.
        context.pins().edit { putBoolean(segment, intent.getBooleanExtra("pin", false)) }
        Controls.redraw(context)
    }
}

class OpenPartnerTimer : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (savedInstanceState == null) intent.action?.let(Controls::openingTimer)
        startActivity(Intent(this, BubsieActivity::class.java))
        finish()
    }
}

internal class TimerNotifications(
    private val app: Context,
    private val canPromote: () -> Boolean = { NotificationManagerCompat.from(app).canPostPromotedNotifications() }
) {
    private val manager = app.getSystemService(NotificationManager::class.java)

    fun createChannel() {
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, "Care timers", NotificationManager.IMPORTANCE_LOW)
                .apply { setSound(null, null); enableVibration(false) }
        )
        manager.createNotificationChannel(
            NotificationChannel(AREA, "Care timers · Notification area", NotificationManager.IMPORTANCE_MIN)
                .apply { setSound(null, null); enableVibration(false) }
        )
    }

    private fun channel(state: JSONObject) = if (state.optBoolean("statusBar", true)) CHANNEL else AREA

    private fun importance(channel: String) = if (manager.areNotificationsEnabled()) {
        manager.getNotificationChannel(channel)?.importance ?: NotificationManager.IMPORTANCE_NONE
    } else NotificationManager.IMPORTANCE_NONE

    fun enabled(state: JSONObject) = importance(channel(state)) != NotificationManager.IMPORTANCE_NONE

    fun liveUpdatesAvailable() = importance(CHANNEL) > NotificationManager.IMPORTANCE_MIN && canPromote()

    private fun visibleTimers(timers: JSONObject): Map<String, JSONObject> {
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
        val channel = channel(state)
        val importance = importance(channel)
        val pins = app.pins()
        val stalePins = pins.all.keys.toMutableSet()
        if (channel == CHANNEL) {
            for (event in visible.values) stalePins.remove(event.getString("finish"))
        }
        if (stalePins.isNotEmpty()) pins.edit { stalePins.forEach { remove(it) } }
        for (posted in manager.activeNotifications) {
            if (posted.notification.channelId in setOf(CHANNEL, AREA) &&
                (posted.notification.channelId != channel || posted.tag !in visible ||
                    importance == NotificationManager.IMPORTANCE_NONE)
            ) {
                manager.cancel(posted.tag, posted.id)
            }
        }
        if (visible.isEmpty() || importance == NotificationManager.IMPORTANCE_NONE) return
        val ambiguous = state.optBoolean("multiple") || timers.length() > 1
        val allowLive = channel == CHANNEL && liveUpdatesAvailable()
        for ((tag, event) in visible) {
            manager.notify(tag, 1, notification(state, event, redact, ambiguous, allowLive))
        }
    }

    private fun builder(channel: String, event: JSONObject, open: PendingIntent, actions: Boolean, pin: Boolean? = null): NotificationCompat.Builder {
        val builder = NotificationCompat.Builder(app, channel)
            .setSmallIcon(R.drawable.ic_timer)
            .setCategory(if (Build.VERSION.SDK_INT >= 31) Notification.CATEGORY_STOPWATCH else Notification.CATEGORY_STATUS)
            .setContentIntent(open)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setSilent(true)
            .setDeleteIntent(broadcast(TimerDismissal::class.java, event.getString("finish")))
            .setWhen(0)
            .setShowWhen(false)
        if (!actions) return builder
        fun action(key: String, label: String) {
            builder.addAction(0, label, broadcast(TimerReceiver::class.java, event.getString(key)))
        }
        action("finish", "Finish")
        action("toggle", if (event.isNull("elapsed")) "Pause" else "Resume")
        if (pin != null) {
            val intent = Intent(app, TimerPin::class.java)
                .setAction(event.getString("finish")).putExtra("pin", pin)
            val tap = PendingIntent.getBroadcast(app, if (pin) 1 else 0, intent, PendingIntent.FLAG_IMMUTABLE)
            builder.addAction(0, if (pin) "Pin" else "Unpin", tap)
        } else if (!event.isNull("switch")) action("switch", "Switch sides")
        return builder
    }

    internal fun notification(
        state: JSONObject, event: JSONObject, redact: Boolean, ambiguous: Boolean, allowLive: Boolean
    ): Notification {
        val channel = channel(state)
        val details = state.optBoolean("lockScreenDetails")
        val canPin = allowLive && event.optBoolean("canPin") && event.isNull("elapsed")
        val intent = if (canPin && !event.isNull("pinOffer")) {
            Intent(app, OpenPartnerTimer::class.java).setAction(event.getString("finish"))
        } else {
            Intent(app, BubsieActivity::class.java)
        }
        val open = PendingIntent.getActivity(app, 0, intent, PendingIntent.FLAG_IMMUTABLE)
        val hidden = builder(channel, event, open, actions = !ambiguous).setContentTitle("Bubsie timer")
        if (ambiguous) hidden.setContentText("Unlock to manage timers")
        val publicVersion = hidden.build()
        if (redact && !details) return publicVersion
        val side = event.string("side")?.let { " · $it" }.orEmpty()
        val pin = if (canPin) {
            !app.pins().getBoolean(event.getString("finish"), event.optBoolean("autoPin"))
        } else null
        val builder = builder(channel, event, open, actions = true, pin)
            .setSmallIcon(if (event.optString("kind") == "sleep") R.drawable.ic_sleep else R.drawable.ic_timer)
            .setContentTitle(event.getString("baby") + " · " + event.getString("title") + side)
            .setVisibility(if (details) NotificationCompat.VISIBILITY_PUBLIC else NotificationCompat.VISIBILITY_PRIVATE)
            .setPublicVersion(publicVersion)
        event.string("elapsed")?.let { return builder.setContentText("Paused · $it").build() }
        val start = event.getLong("start")
        val time = DateFormat.getTimeFormat(app).format(Date(start))
        builder.setContentText("Active · Started at $time")
            .setWhen(start).setShowWhen(true).setUsesChronometer(true)
        if (allowLive && (event.optBoolean("liveUpdate") || pin == false)) {
            // Android ticks the chronometer in the chip unless short text overrides it.
            builder.setRequestPromotedOngoing(true)
            val live = builder.build()
            // Android 16's original implementation required EXTRA_COLORIZED.
            // Later releases reject it. Use the system's own eligibility check.
            if (Build.VERSION.SDK_INT == 36 && !live.hasPromotableCharacteristics()) {
                val legacy = builder.setColorized(true).build()
                if (legacy.hasPromotableCharacteristics()) return legacy
            }
            return live
        }
        return builder.build()
    }

    private fun broadcast(receiver: Class<out BroadcastReceiver>, command: String) =
        PendingIntent.getBroadcast(app, 0, Intent(app, receiver).setAction(command), PendingIntent.FLAG_IMMUTABLE)
}
