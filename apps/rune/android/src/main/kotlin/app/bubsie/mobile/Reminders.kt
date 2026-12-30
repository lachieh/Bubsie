package app.bubsie.mobile

import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import androidx.core.app.NotificationCompat
import androidx.core.content.edit
import androidx.core.net.toUri
import org.json.JSONObject

private const val CHANNEL = "care_reminders"
private const val NOTIFICATION = 2

class ReminderReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val reminders = Reminders(context)
        when (val action = intent.action ?: return) {
            Intent.ACTION_BOOT_COMPLETED, Intent.ACTION_MY_PACKAGE_REPLACED -> reminders.restore()
            else -> reminders.deliver(action, intent.getLongExtra("at", 0))
        }
    }
}

internal class Reminders(private val app: Context) {
    private val manager = app.getSystemService(NotificationManager::class.java)
    private val alarms = app.getSystemService(AlarmManager::class.java)
    private val store = app.getSharedPreferences(CHANNEL, Context.MODE_PRIVATE)
    private val items get() = JSONObject(store.getString("items", "{}")!!)

    fun createChannel() {
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, "Care reminders", NotificationManager.IMPORTANCE_DEFAULT)
        )
    }

    val enabled: Boolean
        get() = manager.areNotificationsEnabled() &&
            (manager.getNotificationChannel(CHANNEL)?.importance ?: NotificationManager.IMPORTANCE_NONE) >
            NotificationManager.IMPORTANCE_NONE

    // The scoped key and deadline are the identity. An already queued broadcast
    // must keep its old deadline when an edit replaces the pending alarm.
    private fun alarm(key: String, at: Long): PendingIntent {
        val intent = Intent(app, ReminderReceiver::class.java)
            .setAction(key)
            .setData("bubsie-reminder:$at".toUri())
            .putExtra("at", at)
        return PendingIntent.getBroadcast(app, 0, intent, PendingIntent.FLAG_IMMUTABLE)
    }

    private fun schedule(key: String, at: Long) {
        if (at > System.currentTimeMillis() && store.getLong(key, 0) != at) {
            alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, alarm(key, at))
        }
    }

    fun restore() {
        val saved = items
        for (key in saved.keys()) schedule(key, saved.getLong(key))
    }

    fun update(snapshot: JSONObject, first: Boolean) {
        val previous = items
        val next = snapshot.getJSONObject("items")
        val silent = snapshot.getBoolean("silent")
        if (!first && previous.toString() == next.toString() && silent == store.getBoolean("silent", false)) return
        store.edit {
            putString("items", next.toString())
            putBoolean("silent", silent)
            for (key in previous.keys()) {
                val at = previous.getLong(key)
                if (next.optLong(key, -1) == at) continue
                alarms.cancel(alarm(key, at))
                manager.cancel(key, NOTIFICATION)
                remove(key)
            }
        }
        for (key in next.keys()) {
            val at = next.getLong(key)
            if (first || previous.optLong(key, -1) != at) schedule(key, at)
        }
    }

    fun deliver(key: String, at: Long, now: Long = System.currentTimeMillis()) {
        if (at <= 0 || at > now || items.optLong(key) != at || store.getLong(key, 0) == at) return
        store.edit { putLong(key, at) }
        if (!enabled) return
        val title = when (key.substringAfterLast('/')) {
            "feed" -> "Feeding reminder"
            "pump" -> "Pumping reminder"
            "diaper" -> "Diaper reminder"
            "sleep" -> "Sleep reminder"
            else -> return
        }
        val open = PendingIntent.getActivity(app, 0, Intent(app, BubsieActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val builder = NotificationCompat.Builder(app, CHANNEL)
            .setSmallIcon(R.drawable.ic_timer)
            .setCategory(Notification.CATEGORY_REMINDER)
            .setContentTitle("Bubsie reminder")
            .setContentIntent(open)
            .setAutoCancel(true)
            .setSilent(store.getBoolean("silent", false))
            .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
        val redacted = builder.build()
        manager.notify(key, NOTIFICATION, builder.setPublicVersion(redacted)
            .setContentTitle(title).setContentText("Open Bubsie to check your log.").build())
    }
}
