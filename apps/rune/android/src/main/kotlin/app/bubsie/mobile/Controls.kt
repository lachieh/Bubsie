package app.bubsie.mobile

import android.app.KeyguardManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import dev.rune.RuneView
import org.json.JSONObject
import java.lang.ref.WeakReference

internal object Controls {
    private const val CHANNEL = "care_timers"
    private val main = Handler(Looper.getMainLooper())
    private var activity = WeakReference<BubsieActivity>(null)
    private var background: RuneView? = null
    private lateinit var app: Context
    private var snapshot: String? = null
    private val queue = mutableListOf<String>()
    val listeners = mutableSetOf<CareTile>()
    var state = JSONObject()
        private set

    private external fun bind()
    private external fun send(command: String)

    private fun init(context: Context) {
        app = context.applicationContext
        System.loadLibrary("bubsie")
        bind()
        app.getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(CHANNEL, "Care timers", NotificationManager.IMPORTANCE_LOW)
        )
    }

    fun attach(host: BubsieActivity) {
        init(host)
        background?.onDestroy()
        background = null
        activity = WeakReference(host)
        snapshot = null
    }

    fun detach(host: BubsieActivity) {
        if (activity.get() === host) {
            activity.clear()
            snapshot = null
            state = JSONObject()
        }
    }

    // A cold broadcast needs the same Rune setup, vault and workers as the app.
    fun ensure(context: Context) {
        if (activity.get() == null && background == null) {
            init(context)
            background = RuneView(app, "bubsie")
        }
    }

    fun dispatch(context: Context, command: String) {
        ensure(context)
        if (snapshot == null) queue.add(command) else send(command)
    }

    @JvmStatic fun update(data: String) {
        main.post {
            if (data == snapshot) return@post
            snapshot = data
            state = if (data == "null") JSONObject() else JSONObject(data)
            render()
            queue.forEach { send(it) }
            queue.clear()
        }
    }

    fun render() {
        if (snapshot == null) return
        listeners.forEach { it.refresh() }
        val manager = app.getSystemService(NotificationManager::class.java)
        if (!manager.areNotificationsEnabled()) return
        for (kind in listOf("sleep", "feed", "pump")) {
            val event = state.optJSONObject(kind)
            val id = kind.hashCode()
            if (event == null || !event.has("finish")) {
                manager.cancel(id)
                continue
            }
            manager.notify(id, notification(event, false))
        }
    }

    private fun notification(event: JSONObject, redacted: Boolean): Notification {
        val paused = !event.isNull("elapsed")
        val builder = Notification.Builder(app, CHANNEL)
            .setSmallIcon(R.drawable.ic_timer)
            .setCategory(if (Build.VERSION.SDK_INT >= 31) Notification.CATEGORY_STOPWATCH else Notification.CATEGORY_STATUS)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setShowWhen(false)
        if (redacted) {
            builder.setContentTitle("Bubsie timer")
            if (state.optBoolean("multiple") || listOf("sleep","feed","pump").count {
                    state.optJSONObject(it)?.has("finish") == true
                } > 1) return builder.setContentText("Unlock to manage timers").build()
        } else {
            val side = if (event.isNull("side")) "" else " · " + event.getString("side")
            builder.setContentTitle(state.getString("baby") + " · " + event.getString("title") + side)
                .setVisibility(Notification.VISIBILITY_PRIVATE)
                .setPublicVersion(notification(event, true))
            if (paused) builder.setContentText("Paused · " + event.getString("elapsed"))
            else builder.setWhen(event.getLong("start")).setShowWhen(true).setUsesChronometer(true)
        }
        fun action(key: String, label: String) {
            val command = event.getString(key)
            val intent = Intent(app, TimerReceiver::class.java).setAction(command)
            val pending = PendingIntent.getBroadcast(app, 0, intent, PendingIntent.FLAG_IMMUTABLE)
            builder.addAction(Notification.Action.Builder(null, label, pending).build())
        }
        action("finish", "Finish")
        action("toggle", if (paused) "Resume" else "Pause")
        if (!event.isNull("switch")) action("switch", "Switch sides")
        return builder.build()
    }
}

class TimerReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val command = intent.action ?: return
        val result = goAsync()
        Controls.dispatch(context, command)
        Handler(Looper.getMainLooper()).postDelayed({ result.finish() }, 8000)
    }
}

abstract class CareTile(private val kind: String) : TileService() {
    private var command: String? = null
    override fun onStartListening() {
        Controls.ensure(this)
        Controls.listeners.add(this)
        refresh()
    }

    override fun onStopListening() {
        Controls.listeners.remove(this)
    }

    fun refresh() {
        val tile = qsTile ?: return
        val data = Controls.state.optJSONObject(kind)
        val active = data?.has("finish") == true
        command = when {
            active && kind == "sleep" -> data?.getString("finish")
            active -> null
            else -> data?.optString("create")
        }
        tile.label = when (kind) {
            "sleep" -> if (active) "Stop sleep" else "Start sleep"
            "feed" -> if (active) "Feeding" else "Start feed"
            else -> "Wet diaper"
        }
        tile.state = when {
            data == null -> Tile.STATE_UNAVAILABLE
            active -> Tile.STATE_ACTIVE
            else -> Tile.STATE_INACTIVE
        }
        if (Build.VERSION.SDK_INT >= 29) {
            tile.subtitle = if (isLocked) "Unlock" else Controls.state.optString("baby")
        }
        tile.updateTile()
    }

    override fun onClick() {
        val action = command ?: return
        val perform = Runnable {
            if (command == action) Controls.dispatch(this, action)
        }
        if (isLocked) unlockAndRun(perform) else perform.run()
    }
}

class SleepTile : CareTile("sleep")
class FeedTile : CareTile("feed")
class DiaperTile : CareTile("diaper")
